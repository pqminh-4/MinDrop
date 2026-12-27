use std::path::PathBuf;

use ed25519_dalek::{Signer, SigningKey};
use mindrop_setup::sfx;

const UPDATE_SIGNING_DOMAIN: &str = "mindrop-release-v1";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.first().map(String::as_str) == Some("--keygen") {
        let mut rng = rand::rngs::OsRng;
        let sk = SigningKey::generate(&mut rng);
        let pk = sk.verifying_key();
        println!("PRIVATE_KEY_HEX={}", hex::encode(sk.to_bytes()));
        println!("PUBLIC_KEY_HEX={}", hex::encode(pk.as_bytes()));
        return;
    }

    if args.first().map(String::as_str) == Some("--sign-manifest") {
        run_sign_manifest(&args[1..]);
        return;
    }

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
        eprintln!(
            "Usage:\n  mindrop-packager --stub <stub.exe> --out <setup.exe> --file <MinDrop.exe> [--file ...]\n  mindrop-packager --keygen\n  mindrop-packager --sign-manifest --key-env <ENV_VAR> --version <VER> --min-supported <MIN> --file-name <NAME> --size-bytes <BYTES> --sha256 <HEX> --url <URL>"
        );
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

fn run_sign_manifest(args: &[String]) {
    let mut key_env: Option<String> = None;
    let mut version: Option<String> = None;
    let mut min_supported = String::new();
    let mut file_name: Option<String> = None;
    let mut size_bytes: Option<u64> = None;
    let mut sha256: Option<String> = None;
    let mut url: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--key-env" if i + 1 < args.len() => {
                key_env = Some(args[i + 1].clone());
                i += 2;
            }
            "--version" if i + 1 < args.len() => {
                version = Some(args[i + 1].clone());
                i += 2;
            }
            "--min-supported" if i + 1 < args.len() => {
                min_supported = args[i + 1].clone();
                i += 2;
            }
            "--file-name" if i + 1 < args.len() => {
                file_name = Some(args[i + 1].clone());
                i += 2;
            }
            "--size-bytes" if i + 1 < args.len() => {
                size_bytes = args[i + 1].parse::<u64>().ok();
                i += 2;
            }
            "--sha256" if i + 1 < args.len() => {
                sha256 = Some(args[i + 1].clone());
                i += 2;
            }
            "--url" if i + 1 < args.len() => {
                url = Some(args[i + 1].clone());
                i += 2;
            }
            other => {
                eprintln!("Unknown --sign-manifest argument: {other}");
                std::process::exit(2);
            }
        }
    }

    let env_name = key_env.unwrap_or_else(|| "MINDROP_RELEASE_ED25519_KEY".into());
    let key_hex = std::env::var(&env_name).unwrap_or_else(|_| {
        eprintln!("Missing Ed25519 private key in environment variable {env_name}");
        std::process::exit(1);
    });
    let key_bytes = hex::decode(key_hex.trim()).unwrap_or_else(|e| {
        eprintln!("Invalid hex in {env_name}: {e}");
        std::process::exit(1);
    });
    let seed: [u8; 32] = key_bytes.try_into().unwrap_or_else(|_| {
        eprintln!("Ed25519 private key in {env_name} must be exactly 32 bytes (64 hex chars)");
        std::process::exit(1);
    });
    let signing_key = SigningKey::from_bytes(&seed);

    let (Some(ver), Some(fname), Some(sz), Some(sha), Some(dl_url)) =
        (version, file_name, size_bytes, sha256, url)
    else {
        eprintln!(
            "Missing required arguments for --sign-manifest (--version, --file-name, --size-bytes, --sha256, --url)"
        );
        std::process::exit(2);
    };

    let payload = format!(
        "{UPDATE_SIGNING_DOMAIN}\nversion={}\nmin_supported={}\nfile_name={}\nsize_bytes={}\nsha256={}\nurl={}\n",
        ver.trim(),
        min_supported.trim(),
        fname.trim(),
        sz,
        sha.trim().to_ascii_lowercase(),
        dl_url.trim(),
    );
    let sig = signing_key.sign(payload.as_bytes());
    println!("{}", hex::encode(sig.to_bytes()));
}
