#[path = "../transcription.rs"]
mod transcription;

use anyhow::Result;
use clap::Parser;
use office_oxide::Document;
use serde_json;
use std::{fs::File, io::Write, path::PathBuf, process::Command};

#[derive(Parser, Debug)]
struct Cli {
    /// Save the raw office_oxide IR to a file for debugging
    #[arg(long = "ir", default_value_t = false)]
    save_ir: bool,

    /// Word document transcription
    file: PathBuf,
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    let in_file = cli.file.canonicalize()?;
    let in_file = Document::open(in_file)?;

    let trans = transcription::parse_word_transcription(&in_file)?;
    let trans = serde_json::to_string_pretty(&trans)?;

    let mut out_file = cli.file.clone().canonicalize()?;
    out_file.set_extension("json");
    let mut out_file = File::create(out_file)?;
    out_file.write_all(trans.as_bytes())?;

    if cli.save_ir {
        let mut ir_file = cli.file.clone().canonicalize()?;
        ir_file.set_extension("ir.json");
        let mut ir_file = File::create(ir_file)?;
        let ir = serde_json::to_string_pretty(&in_file.to_ir())?;
        ir_file.write_all(ir.as_bytes())?;
    }

    Ok(())
}
