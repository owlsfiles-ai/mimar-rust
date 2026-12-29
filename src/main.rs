use std::process::ExitCode;

fn usage() -> ExitCode {
    eprintln!("mimar (Rust edition) 0.1.0 — Mi'mar CAD seed");
    eprintln!("usage: mimar info <file.dxf>");
    eprintln!("       mimar svg  <file.dxf> <out.svg>   (refuses to overwrite the input)");
    eprintln!("       mimar check <file.dxf>");
    ExitCode::from(2)
}

fn load(path: &str) -> Result<mimar::Drawing, ExitCode> {
    let bytes = std::fs::read(path).map_err(|e| {
        eprintln!("error: cannot read {path}: {e}"); ExitCode::from(1)
    })?;
    let text = String::from_utf8_lossy(&bytes);
    mimar::parse_dxf(&text).map_err(|e| {
        eprintln!("error: {path}: {e}"); ExitCode::from(1)
    })
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("info") if args.len() == 3 => {
            let d = match load(&args[2]) { Ok(d) => d, Err(c) => return c };
            println!("entities: {}", d.entities.len());
            for (k, n) in d.kinds() { println!("  {k}: {n}"); }
            println!("layers:");
            for (l, n) in d.layers() { println!("  {l}: {n}"); }
            match d.bbox() {
                Some(b) => println!("bbox: ({}, {}) .. ({}, {})  size {} x {}",
                    b.min.x, b.min.y, b.max.x, b.max.y, b.width(), b.height()),
                None => println!("bbox: (empty drawing)"),
            }
            for (k, n) in &d.skipped { println!("skipped (unsupported yet): {k} x{n}"); }
            for w in &d.warnings { eprintln!("warning: {w}"); }
            ExitCode::SUCCESS
        }
        Some("svg") if args.len() == 4 => {
            if std::fs::canonicalize(&args[2]).ok()
                == std::fs::canonicalize(&args[3]).ok()
                && std::path::Path::new(&args[3]).exists() {
                eprintln!("error: output would overwrite the input drawing");
                return ExitCode::from(1);
            }
            let d = match load(&args[2]) { Ok(d) => d, Err(c) => return c };
            let tmp = format!("{}.tmp", args[3]);
            if let Err(e) = std::fs::write(&tmp, mimar::to_svg(&d)) {
                eprintln!("error: cannot write {tmp}: {e}"); return ExitCode::from(1);
            }
            if let Err(e) = std::fs::rename(&tmp, &args[3]) {
                eprintln!("error: cannot move {tmp} to {}: {e}", args[3]);
                return ExitCode::from(1);
            }
            println!("wrote {} ({} entities)", args[3], d.entities.len());
            ExitCode::SUCCESS
        }
        Some("check") if args.len() == 3 => {
            let d = match load(&args[2]) { Ok(d) => d, Err(c) => return c };
            let issues = mimar::validate(&d);
            if issues.is_empty() {
                println!("ok: {} entities, no issues", d.entities.len());
                ExitCode::SUCCESS
            } else {
                for i in &issues { println!("issue: {i}"); }
                ExitCode::from(1)
            }
        }
        _ => usage(),
    }
}
