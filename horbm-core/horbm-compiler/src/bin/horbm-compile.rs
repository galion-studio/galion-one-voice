// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! `horbm-compile` — write one `.horbm` pack from local directories.

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use horbm_compiler::{compile_to_path, WINDOWS_KNOWLEDGE_DIR};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("horbm-compile: {message}");
            ExitCode::from(1)
        }
    }
}

fn run() -> Result<(), String> {
    let mut cards: Option<PathBuf> = None;
    let mut tsv: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            "--cards" => {
                cards = Some(PathBuf::from(need(&mut args, "--cards")?));
            }
            "--tsv" => {
                tsv = Some(PathBuf::from(need(&mut args, "--tsv")?));
            }
            "--out" => {
                out = Some(PathBuf::from(need(&mut args, "--out")?));
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if cards.is_none() {
        if let Ok(value) = env::var("GALION_HORBM_KNOWLEDGE") {
            let path = PathBuf::from(value.trim());
            if path.is_dir() {
                cards = Some(path);
            }
        } else {
            let laptop = PathBuf::from(WINDOWS_KNOWLEDGE_DIR);
            if laptop.is_dir() {
                cards = Some(laptop);
            }
        }
    }
    let out = out.ok_or_else(|| "need --out FILE.horbm".to_string())?;
    if cards.is_none() && tsv.is_none() {
        return Err("need --cards DIR and/or --tsv DIR".to_string());
    }
    let stats = compile_to_path(cards.as_deref(), tsv.as_deref(), &out).map_err(|err| err.to_string())?;
    println!("{}", stats.log_line(&out));
    Ok(())
}

fn need(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next()
        .ok_or_else(|| format!("{flag} needs a path"))
}

fn print_help() {
    println!(
        "\
horbm-compile --out FILE.horbm [--cards DIR] [--tsv DIR]

Compile local JSON knowledge cards and/or TSV (prompt, reply) pairs into
one immutable .horbm pack. Prints record count, byte size, and elapsed ms.

When --cards is omitted, GALION_HORBM_KNOWLEDGE is used if it is a directory.
On the laptop, G:\\galion\\horbm\\knowledge is used when that directory exists."
    );
}
