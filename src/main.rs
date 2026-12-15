use std::{env, fs::File, io::Read, path::Path, process::ExitCode};

fn run() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    match args.next().as_deref().and_then(|a| a.to_str()) {
        Some("probe") => {
            let path = args.next().ok_or("missing game directory")?;
            let root = Path::new(&path);
            if !root.is_dir() { return Err("game directory not found".into()); }
            for (name, found) in xray_rust::probe(root) { println!("{name}: {found}"); }
        }
        Some("ltx") => {
            let path = args.next().ok_or("missing LTX file")?;
            if !Path::new(&path).is_file() { return Err("not a regular file".into()); }
            let mut bytes = Vec::new();
            File::open(path).map_err(|e| e.to_string())?.take(8 * 1024 * 1024 + 1)
                .read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            let parsed = xray_rust::parse_ltx_bytes(&bytes)?;
            println!("Sections: {}", parsed.len());
        }
        Some("vfs") => {
            let root = args.next().ok_or("missing game directory")?;
            let path = args.next().ok_or("missing resource path")?;
            let path = path.to_str().ok_or("resource path must be UTF-8")?;
            let vfs = xray_rust::vfs::Vfs::from_game(Path::new(&root))?;
            let bytes = vfs.read(path, xray_rust::vfs::DEFAULT_LIMIT)?;
            println!("Resource bytes: {}", bytes.len());
        }
        Some("archive") => {
            let path = args.next().ok_or("missing archive path")?;
            let chunks = xray_rust::archive::inspect_file(Path::new(&path))?;
            println!("Experimental envelope inspection: {} chunks", chunks.len());
            for chunk in chunks {
                println!("id={} compressed={} offset={} size={}", chunk.id, chunk.compressed, chunk.offset, chunk.size);
            }
        }
        Some("dds") => {
            let path = args.next().ok_or("missing DDS file")?;
            if !Path::new(&path).is_file() { return Err("not a regular file".into()); }
            let mut bytes = Vec::new();
            File::open(path).map_err(|e| e.to_string())?.take(148)
                .read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            println!("{:?}", xray_rust::formats::dds_header(&bytes)?);
        }
        Some("ogf") | Some("omf") => {
            let path = args.next().ok_or("missing model or motion file")?;
            if !Path::new(&path).is_file() { return Err("not a regular file".into()); }
            let stream = File::open(path).map_err(|e| e.to_string())?;
            for chunk in xray_rust::formats::model_chunks(stream)? {
                println!("{chunk:?}");
            }
        }
        Some("xrf") => {
            let exe = args.next().ok_or("missing XRF executable path")?;
            let op = args.next().ok_or("missing operation")?;
            let operation = op.to_str().and_then(xray_rust::upstream::Operation::parse)
                .ok_or("unknown XRF operation")?;
            let input = args.next().ok_or("missing input")?;
            if args.next().is_some() { return Err("unexpected extra arguments".into()); }
            xray_rust::upstream::inspect(Path::new(&exe), operation, Path::new(&input))?;
            return Ok(());
        }
        Some("--version") => println!("XRay-Rust {}", env!("CARGO_PKG_VERSION")),
        None | Some("--help") => println!("XRay-Rust prototype\nUsage: xray-rust probe <game-directory> | ltx <file> | vfs <game-directory> <resource> | archive <file> | dds <file> | ogf <file> | omf <file> | xrf <executable> <operation> <input> | --version"),
        _ => return Err("unknown command; use --help".into()),
    }
    if args.next().is_some() { return Err("unexpected extra arguments".into()); }
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => { eprintln!("{e}"); ExitCode::FAILURE }
    }
}
