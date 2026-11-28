//! Offline WAV or live mic into the 80 ms duplex loop.
//! Events are JSONL on stdout, or `--log`. No socket is opened.

use std::env;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use horbm_duplex_poc::{
    cap_blas_threads, open_mouth, parse_mouth, read_wav, write_wav, Duplex, Event, FrameOut, Mouth,
    MouthKind, Partials, PrefixIndex, ScriptedPartials, VoskPartials, FRAME_SAMPLES,
};
use s2_speak::decode_dict;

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
    let mut out_path: Option<PathBuf> = None;
    let mut dict_path: Option<PathBuf> = None;
    let mut mouth_name: Option<String> = None;
    let mut stub_mouth = false;
    let mut mic = false;
    let mut measure = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--wav" => wav = Some(need(&mut args, "--wav")?),
            "--partials" => partials = Some(need(&mut args, "--partials")?),
            "--log" => log_path = Some(need(&mut args, "--log")?),
            "--out" => out_path = Some(need(&mut args, "--out")?),
            "--dict" => dict_path = Some(need(&mut args, "--dict")?),
            "--mouth" => mouth_name = Some(need_string(&mut args, "--mouth")?),
            "--stub-mouth" => stub_mouth = true,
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
    let kind = mouth_kind(mouth_name.as_deref(), stub_mouth)?;
    if measure {
        let report = horbm_duplex_poc::measure_with(kind)?;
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
    let dict = match &dict_path {
        Some(path) => Some(load_dict(path)?),
        None => None,
    };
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
            kind,
            dict.as_deref(),
            out_path.as_deref(),
            &mut log,
        )
    } else {
        drive_mic(
            partials.as_deref(),
            model.as_deref(),
            lib.as_deref(),
            kind,
            dict.as_deref(),
            out_path.as_deref(),
            &mut log,
        )
    }
}

fn mouth_kind(name: Option<&str>, stub: bool) -> Result<MouthKind, String> {
    let kind = match name {
        Some(name) => parse_mouth(name)?,
        None => MouthKind::Matcha,
    };
    if stub && name.is_some() && kind != MouthKind::Stub {
        return Err("--stub-mouth and --mouth disagree".into());
    }
    if stub {
        Ok(MouthKind::Stub)
    } else {
        Ok(kind)
    }
}

fn load_dict(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|err| format!("{}: {err}", path.display()))?;
    decode_dict(&bytes)
}

fn drive(
    pcm: &[i16],
    partials: Option<&Path>,
    model: Option<&Path>,
    lib: Option<&Path>,
    kind: MouthKind,
    dict: Option<&str>,
    out_path: Option<&Path>,
    log: &mut dyn Write,
) -> Result<(), String> {
    let mouth = open_mouth(kind, dict)?;
    if let Some(path) = partials {
        let cues = load_partials(path)?;
        let mut duplex = Duplex::new(mouth, ScriptedPartials::new(cues), PrefixIndex::fixture());
        duplex.set_cut(kind.cut());
        duplex.set_finish(true);
        let spoken = pump(&mut duplex, pcm, log)?;
        write_out(out_path, &spoken)
    } else if let Some(model) = model {
        let ear = VoskPartials::open(model, lib)?;
        let mut duplex = Duplex::new(mouth, ear, PrefixIndex::fixture());
        duplex.set_cut(kind.cut());
        duplex.set_finish(true);
        let spoken = pump(&mut duplex, pcm, log)?;
        write_out(out_path, &spoken)
    } else {
        Err("pass --partials or --vosk-model. No transcript was invented.".into())
    }
}

fn drive_mic(
    partials: Option<&Path>,
    model: Option<&Path>,
    lib: Option<&Path>,
    kind: MouthKind,
    dict: Option<&str>,
    out_path: Option<&Path>,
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
    let mouth = open_mouth(kind, dict)?;
    let result = if let Some(path) = partials {
        let cues = load_partials(path)?;
        let mut duplex = Duplex::new(mouth, ScriptedPartials::new(cues), PrefixIndex::fixture());
        duplex.set_cut(kind.cut());
        duplex.set_finish(true);
        let spoken = pump_reader(&mut duplex, &mut stdout, log)?;
        write_out(out_path, &spoken)
    } else if let Some(model) = model {
        let ear = VoskPartials::open(model, lib)?;
        let mut duplex = Duplex::new(mouth, ear, PrefixIndex::fixture());
        duplex.set_cut(kind.cut());
        duplex.set_finish(true);
        let spoken = pump_reader(&mut duplex, &mut stdout, log)?;
        write_out(out_path, &spoken)
    } else {
        Err("pass --partials or --vosk-model. No transcript was invented.".into())
    };
    let _ = child.kill();
    let _ = child.wait();
    result
}

fn pump<M: Mouth, P: Partials>(
    duplex: &mut Duplex<M, P>,
    pcm: &[i16],
    log: &mut dyn Write,
) -> Result<Vec<i16>, String> {
    let mut offset = 0usize;
    let mut logged = 0usize;
    let mut spoken = Vec::new();
    while offset + FRAME_SAMPLES <= pcm.len() {
        let frame = &pcm[offset..offset + FRAME_SAMPLES];
        let out: FrameOut = duplex
            .tick(frame)
            .map_err(|got| format!("frame is {got} samples"))?;
        spoken.extend_from_slice(&out.pcm);
        write_new(duplex.events(), &mut logged, log)?;
        offset += FRAME_SAMPLES;
    }
    drain(duplex, &mut spoken, &mut logged, log)?;
    Ok(spoken)
}

fn pump_reader<M: Mouth, P: Partials>(
    duplex: &mut Duplex<M, P>,
    input: &mut dyn Read,
    log: &mut dyn Write,
) -> Result<Vec<i16>, String> {
    let mut logged = 0usize;
    let mut spoken = Vec::new();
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
        let out = duplex
            .tick(&frame)
            .map_err(|got| format!("frame is {got} samples"))?;
        spoken.extend_from_slice(&out.pcm);
        write_new(duplex.events(), &mut logged, log)?;
    }
    drain(duplex, &mut spoken, &mut logged, log)?;
    Ok(spoken)
}

fn drain<M: Mouth, P: Partials>(
    duplex: &mut Duplex<M, P>,
    spoken: &mut Vec<i16>,
    logged: &mut usize,
    log: &mut dyn Write,
) -> Result<(), String> {
    let silence = [0i16; FRAME_SAMPLES];
    let mut guard = 0u32;
    while duplex.talking() && guard < 125 {
        let out = duplex
            .tick(&silence)
            .map_err(|got| format!("frame is {got} samples"))?;
        spoken.extend_from_slice(&out.pcm);
        write_new(duplex.events(), logged, log)?;
        guard += 1;
    }
    Ok(())
}

fn write_out(path: Option<&Path>, pcm: &[i16]) -> Result<(), String> {
    let Some(path) = path else {
        return Ok(());
    };
    write_wav(path, pcm).map_err(|err| err.0)?;
    eprintln!("wrote {} samples {} rate 16000", path.display(), pcm.len());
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
    need_string(args, flag).map(PathBuf::from)
}

fn need_string(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next().ok_or_else(|| format!("{flag} needs a value"))
}

fn print_help() {
    eprintln!(
        "horbm-duplex-poc\n\
         \n\
         --measure                         synthetic two-sided gate, prints numbers\n\
         --mouth matcha|piper|chimera|stub matcha is the default\n\
         --stub-mouth                      same as --mouth stub\n\
         --dict <cmudict>                  optional CMUdict (.txt or .gz); else letter-to-sound\n\
         --wav <file.wav>                  16-bit PCM (resampled to 16 kHz mono)\n\
         --partials <file.jsonl>           scripted lines {{\"t_ms\":0,\"text\":\"where\"}}\n\
         --out <file.wav>                  what the mouth played, 16 kHz mono, not committed\n\
         --vosk-model <dir>                streaming partials, CPU, no GPU init\n\
         --vosk-lib <libvosk.so>           optional dlopen path\n\
         --mic                             arecord on the default device, or an error\n\
         --log <file.jsonl>                events (default stdout)\n\
         \n\
         The ear loop is one thread. Matcha and Piper synthesize on a sherpa worker\n\
         so a tick does not wait on ONNX. OMP_NUM_THREADS and OPENBLAS_NUM_THREADS\n\
         are set to 2 before Vosk loads. A card miss is exactly \"I don't know.\"\n\
         No socket is bound.\n\
         Exit 0 is the gate or a finished file. Exit 1 is a failed gate, a missing\n\
         voice, or a bad argument. Timing is for the laptop; this binary only\n\
         records mouth and first_audio_ms on each reply."
    );
}
