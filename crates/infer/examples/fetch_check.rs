use std::path::PathBuf;
use std::time::Instant;

use pith_infer::{ModelSpec, download};

const USAGE: &str = "usage: fetch_check <url> <bytes> <sha256> <dir>";

fn leaked(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [url, bytes, sha256, dir] = args.as_slice() else {
        eprintln!("{USAGE}");
        std::process::exit(2);
    };
    let spec = ModelSpec {
        file: "fetch-check.bin",
        url: leaked(url.clone()),
        bytes: bytes.parse().expect(USAGE),
        sha256: leaked(sha256.clone()),
    };
    let started = Instant::now();
    let result = download(&spec, &PathBuf::from(dir), &|| false, &|transfer| {
        println!(
            "{:>6.2}s  {:>3}%  {}  speed {:?} B/s",
            started.elapsed().as_secs_f32(),
            transfer.percent(),
            transfer.describe(),
            transfer.bytes_per_second
        );
    });
    match result {
        Ok(path) => println!("ready: {} (checksum ok)", path.display()),
        Err(error) => {
            println!("failed: {error}");
            std::process::exit(1);
        }
    }
}
