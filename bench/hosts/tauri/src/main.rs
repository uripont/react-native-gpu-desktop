use std::io::Write;

use tauri::webview::Color;
use tauri::{WebviewUrl, WebviewWindowBuilder};

/// Called by `window.benchLog(line)`: writes the line to standard output.
#[tauri::command]
fn bench_log(line: String) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

const INIT_SCRIPT: &str =
    "window.benchLog = (line) => window.__TAURI_INTERNALS__.invoke('bench_log', { line });";

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![bench_log])
        .setup(|app| {
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("Bench")
                .inner_size(800.0, 600.0)
                .resizable(false)
                .background_color(Color(0xF4, 0xF5, 0xF7, 0xFF))
                .initialization_script(INIT_SCRIPT)
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running the Tauri application");
}
