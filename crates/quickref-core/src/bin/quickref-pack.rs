// The binary shares the library's dependencies rather than having its own manifest.
#![allow(unused_crate_dependencies)]

use quickref_core::{build_pack, validate_pack};
use std::{env, path::Path, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let result = match args.as_slice() {
        [command, input, output] if command == "build" => {
            build_pack(Path::new(input), Path::new(output))
        }
        [command, input] if command == "validate" => validate_pack(Path::new(input)),
        _ => {
            eprintln!(
                "Usage: quickref-pack build <authoring-directory> <new-pack-directory>\n       quickref-pack validate <pack-or-docset-directory>"
            );
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(pack) => {
            println!("Validated {} {} ({})", pack.name, pack.version, pack.id);
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Invalid pack: {error}");
            ExitCode::FAILURE
        }
    }
}
