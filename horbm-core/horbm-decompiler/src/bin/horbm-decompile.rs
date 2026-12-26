// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! `horbm-decompile` — inspect, dump, verify, and diff HORBM packs.

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use horbm_decompiler::{
    diff_packs, dump_jsonl, dump_markdown, filter_records, inspect_text, open_path,
    open_path_inspect, verify_text, DumpFormat,
};

fn main() -> ExitCode {
    match run(env::args().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("horbm-decompile: {err}");
            if matches!(err, horbm_decompiler::DecompileError::Usage(_)) {
                eprint!("{}", usage_text());
                ExitCode::from(2)
            } else {
                ExitCode::from(1)
            }
        }
    }
}

fn run(args: Vec<String>) -> Result<(), horbm_decompiler::DecompileError> {
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{}", usage_text());
        return Ok(());
    }
    match args[0].as_str() {
        "inspect" => cmd_inspect(&args[1..]),
        "dump" => cmd_dump(&args[1..]),
        "verify" => cmd_verify(&args[1..]),
        "diff" => cmd_diff(&args[1..]),
        other => Err(horbm_decompiler::DecompileError::Usage(format!(
            "unknown subcommand {other}"
        ))),
    }
}

fn cmd_inspect(args: &[String]) -> Result<(), horbm_decompiler::DecompileError> {
    let path = one_path(args, "inspect")?;
    let pack = open_path_inspect(&path)?;
    print!("{}", inspect_text(&pack));
    Ok(())
}

fn cmd_verify(args: &[String]) -> Result<(), horbm_decompiler::DecompileError> {
    let path = one_path(args, "verify")?;
    let pack = open_path(&path)?;
    print!("{}", verify_text(&pack));
    Ok(())
}

fn cmd_dump(args: &[String]) -> Result<(), horbm_decompiler::DecompileError> {
    let mut path = None;
    let mut format = DumpFormat::Jsonl;
    let mut limit = None;
    let mut filter = None;
    let mut out_path = None;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--format" => {
                i += 1;
                let raw = args.get(i).ok_or_else(|| {
                    horbm_decompiler::DecompileError::Usage(
                        "--format needs jsonl or markdown".into(),
                    )
                })?;
                format = DumpFormat::parse(raw).ok_or_else(|| {
                    horbm_decompiler::DecompileError::Usage(format!("unknown dump format {raw}"))
                })?;
            }
            "--limit" => {
                i += 1;
                let raw = args.get(i).ok_or_else(|| {
                    horbm_decompiler::DecompileError::Usage("--limit needs a number".into())
                })?;
                limit = Some(raw.parse::<usize>().map_err(|_| {
                    horbm_decompiler::DecompileError::Usage("--limit must be a number".into())
                })?);
            }
            "--filter" => {
                i += 1;
                filter = Some(
                    args.get(i)
                        .ok_or_else(|| {
                            horbm_decompiler::DecompileError::Usage(
                                "--filter needs a string".into(),
                            )
                        })?
                        .clone(),
                );
            }
            "--out" => {
                i += 1;
                out_path = Some(PathBuf::from(args.get(i).ok_or_else(|| {
                    horbm_decompiler::DecompileError::Usage("--out needs a path".into())
                })?));
            }
            other if other.starts_with('-') => {
                return Err(horbm_decompiler::DecompileError::Usage(format!(
                    "unknown dump flag {other}"
                )));
            }
            other => {
                if path.is_some() {
                    return Err(horbm_decompiler::DecompileError::Usage(
                        "dump takes one pack path".into(),
                    ));
                }
                path = Some(PathBuf::from(other));
            }
        }
        i += 1;
    }
    let path = path
        .ok_or_else(|| horbm_decompiler::DecompileError::Usage("dump needs a pack path".into()))?;
    let pack = open_path(&path)?;
    let selected = filter_records(&pack.records, filter.as_deref(), limit);
    let title = path.display().to_string();
    let body = match format {
        DumpFormat::Jsonl => dump_jsonl(&selected),
        DumpFormat::Markdown => dump_markdown(&selected, &title),
    };
    if let Some(out) = out_path {
        fs::write(&out, body.as_bytes())
            .map_err(|e| horbm_decompiler::DecompileError::io(&out, e))?;
    } else {
        let mut stdout = io::stdout();
        stdout
            .write_all(body.as_bytes())
            .map_err(|e| horbm_decompiler::DecompileError::Io {
                path: "<stdout>".into(),
                message: e.to_string(),
            })?;
    }
    Ok(())
}

fn cmd_diff(args: &[String]) -> Result<(), horbm_decompiler::DecompileError> {
    if args.len() != 2 {
        return Err(horbm_decompiler::DecompileError::Usage(
            "diff needs two pack paths".into(),
        ));
    }
    let left = open_path(&args[0])?;
    let right = open_path(&args[1])?;
    let report = diff_packs(&left.records, &right.records);
    println!("left={}", args[0]);
    println!("right={}", args[1]);
    println!("added={}", report.added.len());
    println!("removed={}", report.removed.len());
    println!("changed={}", report.changed.len());
    println!("unchanged={}", report.unchanged);
    for id in &report.added {
        println!("+ {id}");
    }
    for id in &report.removed {
        println!("- {id}");
    }
    for id in &report.changed {
        println!("~ {id}");
    }
    Ok(())
}

fn one_path(args: &[String], cmd: &str) -> Result<PathBuf, horbm_decompiler::DecompileError> {
    if args.len() != 1 {
        return Err(horbm_decompiler::DecompileError::Usage(format!(
            "{cmd} needs one pack path"
        )));
    }
    Ok(PathBuf::from(&args[0]))
}

fn usage_text() -> &'static str {
    "\
horbm-decompile — inspect HORBM packs, replies.pack, and JSONL dumps

  horbm-decompile inspect <path>
  horbm-decompile dump <path> [--format jsonl|markdown] [--limit N] [--filter STR] [--out PATH]
  horbm-decompile verify <path>
  horbm-decompile diff <left> <right>

Reads .horbm (HORBM\\x01), replies.pack (HREP), and JSONL. Does not write packs.
Packs and dialogue stay off git.
"
}
