use std::io::Read;

use serde_json::json;

#[tokio::main]
async fn main() {
    if std::env::args().any(|arg| arg == "--version") {
        println!("bs-anysearch-engine {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let mut input = String::new();
    if let Err(error) = std::io::stdin().read_to_string(&mut input) {
        println!(
            "{}",
            json!({"error": {"code": "anysearch.stdin", "message": error.to_string()}})
        );
        std::process::exit(1);
    }
    match bs_anysearch_engine::run(&input).await {
        Ok(value) => println!("{value}"),
        Err((code, message)) => {
            println!("{}", json!({"error": {"code": code, "message": message}}));
            std::process::exit(1);
        }
    }
}
