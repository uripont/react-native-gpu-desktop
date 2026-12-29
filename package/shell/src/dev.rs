//! The development loop, built only with the `dev` feature: a release shell has
//! none of this. tools/start.mjs runs the shell on a development bundle that
//! the app's Metro serves. Here: the bundle's URL, the compiler for the
//! updates Fast Refresh sends (shim.cpp's `evalSource`), the reload that ends
//! the process for tools/start.mjs to start it again, and the key that asks
//! for one.

use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use winit::keyboard::{Key, ModifiersState};

use crate::native::Module;

/// The exit status of a shell that the app asked to reload. tools/start.mjs
/// builds the bundle again and starts a shell; any other status ends the loop.
pub(crate) const RELOAD_STATUS: i32 = 75;

/// The URL the development bundle was fetched from (RNGPU_DEV_SERVER). The
/// shell reports it as SourceCode.scriptURL, so the app's asset URLs and its
/// hot updates go to the dev server.
pub(crate) fn bundle_url() -> Option<String> {
    std::env::var("RNGPU_DEV_SERVER")
        .ok()
        .filter(|url| !url.is_empty())
}

/// The native module the prelude's DevSettings reloads through.
pub(crate) fn module() -> Module {
    Module::new().method("reload", |_| reload())
}

/// Ends the process with the reload status. Output is line-buffered, so what
/// was printed is already out.
pub(crate) fn reload() -> ! {
    std::process::exit(RELOAD_STATUS)
}

/// Cmd+R on macOS, Ctrl+R elsewhere: the command modifier of SHORTCUTS.
pub(crate) fn reload_requested(key: &Key, modifiers: ModifiersState) -> bool {
    crate::platform::SHORTCUTS.command(modifiers)
        && matches!(key, Key::Character(c) if c.eq_ignore_ascii_case("r"))
}

static UPDATES: AtomicU64 = AtomicU64::new(0);

/// Compiles one update's source to Hermes bytecode with hermesc (RNGPU_HERMESC,
/// set by tools/start.mjs). Without the optimizer it is quick, which an update
/// needs. A failure carries hermesc's message, with the update named by `url`.
pub(crate) fn compile(code: &str, url: &str) -> Result<Vec<u8>, String> {
    let hermesc = std::env::var_os("RNGPU_HERMESC").ok_or(
        "RNGPU_HERMESC is not set, so the update cannot be compiled (tools/start.mjs sets it)",
    )?;
    let dir = std::env::temp_dir().join(format!("rngpu-dev-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let n = UPDATES.fetch_add(1, Ordering::Relaxed);
    let source = dir.join(format!("update-{n}.js"));
    let bytecode = dir.join(format!("update-{n}.hbc"));
    let result = compile_files(&hermesc, code, &source, &bytecode, url);
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn compile_files(
    hermesc: &OsStr,
    code: &str,
    source: &Path,
    bytecode: &Path,
    url: &str,
) -> Result<Vec<u8>, String> {
    std::fs::write(source, code).map_err(|e| format!("cannot write {}: {e}", source.display()))?;
    // The same flags as bundle-metro.mjs's, without -O.
    let output = Command::new(hermesc)
        .args([
            "-emit-binary",
            "-Wno-undefined-variable",
            "-Wno-direct-eval",
            "-out",
        ])
        .arg(bytecode)
        .arg(source)
        .output()
        .map_err(|e| format!("cannot run hermesc: {e}"))?;
    if !output.status.success() {
        let mut message = String::from_utf8_lossy(&output.stderr).into_owned();
        message.push_str(&String::from_utf8_lossy(&output.stdout));
        // hermesc names the temporary file; the app knows the update by its URL.
        return Err(message.replace(&source.display().to_string(), url));
    }
    std::fs::read(bytecode).map_err(|e| format!("cannot read {}: {e}", bytecode.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cmd_r_on_mac_and_ctrl_r_elsewhere() {
        let r = Key::Character("r".into());
        let plain = ModifiersState::empty();
        let command = if cfg!(target_os = "macos") {
            ModifiersState::SUPER
        } else {
            ModifiersState::CONTROL
        };
        assert!(reload_requested(&r, command));
        assert!(!reload_requested(&r, plain));
        assert!(!reload_requested(&Key::Character("s".into()), command));
    }
}
