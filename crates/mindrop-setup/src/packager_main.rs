use std::path::PathBuf;

use mindrop_setup::sfx;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut stub: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut files: Vec<PathBuf> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--stub" if i + 1 < args.len() => {
                stub = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--out" if i + 1 < args.len() => {
                out = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--file" if i + 1 < args.len() => {
                files.push(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            other => {
                eprintln!("Unknown argument: {other}");
                std::process::exit(2);
            }
        }
    }

    let Some(stub_path) = stub else {
        eprintln!("Usage: mindrop-packager --stub <stub.exe> --out <setup.exe> --file <MinDrop.exe> [--file ...]");
        std::process::exit(2);
    };
    let Some(out_path) = out else {
        eprintln!("Missing --out <setup.exe>");
        std::process::exit(2);
    };

    match sfx::pack_installer(&stub_path, &files, &out_path) {
        Ok(report) => {
            println!("MinDrop MinSetup SFX packaged cleanly:");
            println!("  Output         : {}", out_path.display());
            println!("  Stub bytes     : {}", report.stub_bytes);
            println!("  Raw payload    : {} bytes", report.raw_payload_bytes);
            println!("  LZMA2 payload  : {} bytes", report.compressed_bytes);
            println!("  Final Setup    : {} bytes", report.final_setup_bytes);
            println!("  Payload BLAKE3 : {}", report.payload_blake3_hex);
            println!("  Payload SHA256 : {}", report.payload_sha256_hex);
            println!("  Setup   SHA256 : {}", report.setup_sha256_hex);
        }
        Err(err) => {
            eprintln!("mindrop-packager failed: {err}");
            std::process::exit(1);
        }
    }
}
