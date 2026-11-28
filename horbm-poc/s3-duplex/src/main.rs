//! Offline WAV or live mic into the 80 ms duplex loop.
//! Events are JSONL on stdout, or `--log`. No socket is opened.

use std::env;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use horbm_duplex_poc::{
    cap_blas_threads, read_wav, Duplex, Event, FrameOut, Partials, PrefixIndex, ScriptedPartials,
    StubMouth, VoskPartials, FRAME_SAMPLES,
};

fn main() {
    let code = match run() {
        Ok(()) => 0,
        Err(err) => {
            eprintln!("horbm-duplex-poc: {err}");
            1
        }
    };
    std::process::exit(code);
}

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let mut wav: Option<PathBuf> = None;
    let mut partials: Option<PathBuf> = None;
    let mut log_path: Option<PathBuf> = None;
    let mut model: Option<PathBuf> = None;
    let mut lib: Option<PathBuf> = None;
    let mut mic = false;
    let mut measure = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--wav" => wav = Some(need(&mut args, "--wav")?),
            "--partials" => partials = Some(need(&mut args, "--partials")?),
            "--log" => log_path = Some(need(&mut args, "--log")?),
            "--vosk-model" => model = Some(need(&mut args, "--vosk-model")?),
            "--vosk-lib" => lib = Some(need(&mut args, "--vosk-lib")?),
            "--mic" => mic = true,
            "--measure" => measure = true,
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if measure {
        let report = horbm_duplex_poc::measure();
        print!("{}", report.text());
        if !report.pass {
            return Err("measure gate failed".into());
        }
        return Ok(());
    }
    if mic && wav.is_some() {
        return Err("pass either --wav or --mic".into());
    }
    if !mic && wav.is_none() {
        print_help();
        return Err("pass --wav, --mic, or --measure".into());
    }
    cap_blas_threads();
    let mut log: Box<dyn Write> = match &log_path {
        Some(path) => {
            Box::new(File::create(path).map_err(|err| format!("{}: {err}", path.display()))?)
        }
        None => Box::new(io::stdout()),
    };
    if let Some(path) = wav {
        let pcm = read_wav(&path).map_err(|err| err.0)?;
        drive(
            &pcm,
            partials.as_deref(),
            model.as_deref(),
            lib.as_deref(),
            &mut log,
        )
    } else {
        drive_mic(
            partials.as_deref(),
            model.as_deref(),
            lib.as_deref(),
            &mut log,
        )
    }
}

fn drive(
    pcm: &[i16],
    partials: Option<&Path>,
    model: Option<&Path>,
    lib: Option<&Path>,
    log: &mut dyn Write,
) -> Result<(), String> {
    if let Some(path) = partials {
        let cues = load_partials(path)?;
        let mut duplex = Duplex::new(
            StubMouth::new(),
            ScriptedPartials::new(cues),
            PrefixIndex::fixture(),
        );
        pump(&mut duplex, pcm, log)
    } else if let Some(model) = model {
        let ear = VoskPartials::open(model, lib)?;
        let mut duplex = Duplex::new(StubMouth::new(), ear, PrefixIndex::fixture());
        pump(&mut duplex, pcm, log)
    } else {
        Err("pass --partials or --vosk-model. No transcript was invented.".into())
    }
}

fn drive_mic(
    partials: Option<&Path>,
    model: Option<&Path>,
    lib: Option<&Path>,
    log: &mut dyn Write,
) -> Result<(), String> {
    let mut child = Command::new("arecord")
        .args([
            "-D", "default", "-f", "S16_LE", "-c", "1", "-r", "16000", "-t", "raw", "-q",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("mic is not available (arecord: {err}). No server was started."))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "arecord stdout missing".to_string())?;
    let result = if let Some(path) = partials {
        let cues = load_partials(path)?;
        let mut duplex = Duplex::new(
            StubMouth::new(),
            ScriptedPartials::new(cues),
            PrefixIndex::fixture(),
        );
        pump_reader(&mut duplex, &mut stdout, log)
    } else if let Some(model) = model {
        let ear = VoskPartials::open(model, lib)?;
        let mut duplex = Duplex::new(StubMouth::new(), ear, PrefixIndex::fixture());
        pump_reader(&mut duplex, &mut stdout, log)
    } else {
        Err("pass --partials or --vosk-model. No transcript was invented.".into())
    };
    let _ = child.kill();
    let _ = child.wait();
    result
}

fn pump<P: Partials>(
    duplex: &mut Duplex<StubMouth, P>,
    pcm: &[i16],
    log: &mut dyn Write,
) -> Result<(), String> {
    let mut offset = 0usize;
    let mut logged = 0usize;
    while offset + FRAME_SAMPLES <= pcm.len() {
        let frame = &pcm[offset..offset + FRAME_SAMPLES];
        let out: FrameOut = duplex
            .tick(frame)
            .map_err(|got| format!("frame is {got} samples"))?;
        let _ = out;
        write_new(duplex.events(), &mut logged, log)?;
        offset += FRAME_SAMPLES;
    }
    Ok(())
}

fn pump_reader<P: Partials>(
    duplex: &mut Duplex<StubMouth, P>,
    input: &mut dyn Read,
    log: &mut dyn Write,
) -> Result<(), String> {
    let mut logged = 0usize;
    let mut buf = [0u8; FRAME_SAMPLES * 2];
    loop {
        if read_exact(input, &mut buf).is_err() {
            break;
        }
        let mut frame = [0i16; FRAME_SAMPLES];
        for (index, slot) in frame.iter_mut().enumerate() {
            let at = index * 2;
            *slot = i16::from_le_bytes([buf[at], buf[at + 1]]);
        }
        duplex
            .tick(&frame)
            .map_err(|got| format!("frame is {got} samples"))?;
        write_new(duplex.events(), &mut logged, log)?;
    }
    Ok(())
}

fn write_new(events: &[Event], logged: &mut usize, log: &mut dyn Write) -> Result<(), String> {
    for event in events.iter().skip(*logged) {
        writeln!(log, "{}", event.json()).map_err(|err| err.to_string())?;
    }
    *logged = events.len();
    log.flush().map_err(|err| err.to_string())
}

fn read_exact(input: &mut dyn Read, buf: &mut [u8]) -> io::Result<()> {
    let mut filled = 0;
    while filled < buf.len() {
        match input.read(&mut buf[filled..]) {
            Ok(0) => return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "eof")),
            Ok(n) => filled += n,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        }
    }
    Ok(())
}

fn load_partials(path: &Path) -> Result<Vec<(u64, String)>, String> {
    let file = File::open(path).map_err(|err| format!("{}: {err}", path.display()))?;
    let mut cues = Vec::new();
    for (lineno, line) in BufReader::new(file).lines().enumerate() {
        let line = line.map_err(|err| err.to_string())?;
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let t_ms = json_u64(line, "t_ms")
            .ok_or_else(|| format!("{}:{} missing t_ms", path.display(), lineno + 1))?;
        let text = json_text(line, "text")
            .ok_or_else(|| format!("{}:{} missing text", path.display(), lineno + 1))?;
        cues.push((t_ms, text));
    }
    Ok(cues)
}

fn json_u64(line: &str, key: &str) -> Option<u64> {
    let needle = format!("\"{key}\"");
    let at = line.find(&needle)?;
    let rest = line[at + needle.len()..]
        .trim_start()
        .strip_prefix(':')?
        .trim_start();
    let digits: String = rest.chars().take_while(|ch| ch.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn json_text(line: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let at = line.find(&needle)?;
    let rest = line[at + needle.len()..]
        .trim_start()
        .strip_prefix(':')?
        .trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(escaped) = chars.next() {
                out.push(escaped);
            }
            continue;
        }
        if ch == '"' {
            break;
        }
        out.push(ch);
    }
    Some(out)
}

fn need(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<PathBuf, String> {
    args.next()
        .map(PathBuf::from)
        .ok_or_else(|| format!("{flag} needs a path"))
}

fn print_help() {
    eprintln!(
        "horbm-duplex-poc\n\
         \n\
         --measure                         synthetic two-sided gate, prints numbers\n\
         --wav <file.wav>                  16-bit PCM (resampled to 16 kHz mono)\n\
         --partials <file.jsonl>           scripted lines {{\"t_ms\":0,\"text\":\"where\"}}\n\
         --vosk-model <dir>                streaming partials, CPU, no GPU init\n\
         --vosk-lib <libvosk.so>           optional dlopen path\n\
         --mic                             arecord on the default device, or an error\n\
         --log <file.jsonl>                events (default stdout)\n\
         \n\
         The loop is one thread. OMP_NUM_THREADS and OPENBLAS_NUM_THREADS are set to 2\n\
         before Vosk loads. A card miss is exactly \"I don't know.\" No socket is bound."
    );
}
