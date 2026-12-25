//! テスト用のコマンド（画面なしで調べる・消す）。
//!   cargo run --example cli -- inspect <ファイル>...
//!   cargo run --example cli -- clean <ファイル> <項目ID>...
use share_check_lib::office;
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("inspect") => {
            let reports: Vec<_> = args[1..]
                .iter()
                .map(|p| office::inspect_path(Path::new(p)))
                .collect();
            println!("{}", serde_json::to_string_pretty(&reports).unwrap());
        }
        Some("clean") if args.len() >= 2 => {
            match office::clean_path(Path::new(&args[1]), &args[2..]) {
                Ok(r) => println!("{}", serde_json::to_string_pretty(&r).unwrap()),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        _ => {
            eprintln!("使い方: cli inspect <ファイル>... | cli clean <ファイル> <項目ID>...");
            std::process::exit(2);
        }
    }
}
