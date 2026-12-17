//! Ephemeral host used by the multi-client browser test. Never opens a real vault.
use std::io::{self, BufRead};
use yggdrasil::canvas_server::{self, CanvasServer};

fn main() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let file = dir.path().join("test.ycanvas");
    canvas_server::create(&file)?;
    let server = CanvasServer::open(&file)?;
    println!("{}", server.local_url());
    for cmd in io::stdin().lock().lines() {
        match cmd.map_err(|e| e.to_string())?.as_str() {
            "share" => println!("{}", server.share()?),
            "revoke" => {
                server.revoke();
                println!("revoked");
            }
            "read" => {
                let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
                let value: serde_json::Value =
                    serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                println!("{value}");
            }
            _ => break,
        }
    }
    Ok(())
}
