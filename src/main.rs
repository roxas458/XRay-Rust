use std::{env, fs, path::Path, process::ExitCode};

fn run() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    match args.next().as_deref().and_then(|a| a.to_str()) {
        Some("probe") => {
            let path = args.next().ok_or("missing game directory")?;
            let root = Path::new(&path);
            if !root.is_dir() {
                return Err("game directory not found".into());
            }
            for (name, found) in xray_rust::probe(root) {
                println!("{name}: {found}");
            }
        }
        Some("ltx") => {
            let path = args.next().ok_or("missing LTX file")?;
            let input = fs::read_to_string(path).map_err(|e| e.to_string())?;
            let parsed = xray_rust::parse_ltx(&input)?;
            println!("Sections: {}", parsed.len());
        }
        Some("--version") => println!("XRay-Rust {}", env!("CARGO_PKG_VERSION")),
        _ => println!("XRay-Rust prototype\nUsage: xray-rust probe <game-directory> | ltx <file> | --version"),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
