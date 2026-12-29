//! Where the app's files live: the packaged Resources folder and the
//! bundle's own directory (the base for relative image URIs). Plain
//! `std` paths and the package's own files; nothing here touches the GPU
//! or opens a window.

use std::path::{Path, PathBuf};

/// A packaged app's Resources folder (bytecode, app.json, fonts, assets).
pub(crate) fn resources_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(crate::platform::resources_dir(exe.parent()?))
}

/// Base directory for relative image URIs: the app bundle's directory,
/// set once at startup by whichever runner knows the bundle path.
/// Relative URIs resolve against the working directory until it is set.
static BASE_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Called once by the runner that knows the bundle path, before any paint.
pub(crate) fn set_base_dir(dir: PathBuf) {
    let _ = BASE_DIR.set(without_verbatim_prefix(dir));
}

/// `canonicalize` returns `\\?\C:\...` on Windows, where Windows does not
/// turn the `/` that JS asset URIs add (`Resources/assets/...`) into `\`,
/// so every relative image failed to load. Drop the prefix for drive paths.
fn without_verbatim_prefix(dir: PathBuf) -> PathBuf {
    match dir.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => dir,
    }
}

/// Where relative image URIs (and, through the SourceCode module, the
/// bundle's own script URL) resolve from.
pub(crate) fn base_dir() -> Option<&'static Path> {
    BASE_DIR.get().map(|p| p.as_path())
}

/// What package/tools/build-app.mjs writes about the app into app.json,
/// beside the bytecode.
#[derive(Default, serde::Deserialize)]
#[serde(default)]
pub(crate) struct AppInfo {
    /// The display name: the window's title.
    pub(crate) name: Option<String>,
    /// The bundle identifier, which names the folder of the app's data.
    pub(crate) id: Option<String>,
    pub(crate) version: Option<String>,
    /// The URL schemes whose links open the app.
    pub(crate) schemes: Vec<String>,
    /// The size its window opens at, in CSS px.
    pub(crate) window: Option<WindowSize>,
}

#[derive(Clone, Copy, serde::Deserialize)]
pub(crate) struct WindowSize {
    pub(crate) width: f64,
    pub(crate) height: f64,
}

/// All of it is absent when the bundle is not in a package.
pub(crate) fn app_info() -> AppInfo {
    base_dir()
        .and_then(|dir| std::fs::read(dir.join("app.json")).ok())
        .and_then(|json| serde_json::from_slice(&json).ok())
        .unwrap_or_default()
}

/// The app's id, which names its data folder and its window to the desktop;
/// the shell's own name when the package has none.
pub(crate) fn app_id() -> String {
    app_info().id.unwrap_or_else(|| "rngpu-shell".into())
}

/// The folder for what the app stores: RNGPU_DATA_DIR, else one of the
/// app's own where the system keeps them.
pub(crate) fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = data_dir_override() {
        return Some(dir);
    }
    Some(crate::platform::data_dir()?.join(app_id()))
}

/// The window's icon: Resources/icon.png, halved to at most 256 px. Only
/// Linux and Windows packages have that file: macOS takes the bundle's icon.
pub(crate) fn window_icon() -> Option<winit::window::Icon> {
    let path = resources_dir()?.join("icon.png");
    let icon = std::fs::read(&path)
        .map_err(|e| e.to_string())
        .and_then(|bytes| crate::paint::images::thumbnail(&bytes, 256))
        .and_then(|(rgba, width, height)| {
            winit::window::Icon::from_rgba(rgba, width, height).map_err(|e| e.to_string())
        });
    match icon {
        Ok(icon) => Some(icon),
        Err(message) => {
            log::debug!("no window icon from {}: {message}", path.display());
            None
        }
    }
}

pub(crate) fn data_dir_override() -> Option<PathBuf> {
    crate::platform::env_dir("RNGPU_DATA_DIR")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verbatim_drive_prefix_is_dropped() {
        let plain = PathBuf::from(r"C:\app\Resources");
        assert_eq!(
            without_verbatim_prefix(PathBuf::from(r"\\?\C:\app\Resources")),
            plain
        );
        assert_eq!(without_verbatim_prefix(plain.clone()), plain);
        let unc = PathBuf::from(r"\\?\UNC\host\share");
        assert_eq!(without_verbatim_prefix(unc.clone()), unc);
    }
}
