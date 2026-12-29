//! What differs between operating systems: one file per system, and only
//! the target's own is compiled. Each defines the same functions, so the
//! rest of the shell names no system; a port to another one starts here,
//! with its crates in Cargo.toml's target tables and its packaging in
//! package/tools/build.

#[cfg(any(test, not(target_os = "macos")))]
mod instance;
#[cfg(unix)]
mod unix;

#[cfg(target_os = "macos")]
#[path = "macos/mod.rs"]
mod current;
#[cfg(windows)]
#[path = "windows.rs"]
mod current;
#[cfg(not(any(target_os = "macos", windows)))]
#[path = "linux.rs"]
mod current;

#[cfg(not(target_os = "macos"))]
mod window;
#[cfg(target_os = "macos")]
use current::window;
pub(crate) use window::{ready_to_draw, Accessibility, OpeningWindow};

#[cfg(feature = "secrets")]
pub(crate) use current::credential_store;
pub(crate) use current::{
    data_dir, default_font_files, discard_composition, emoji_font_path, han_families,
    hand_over_link, identify_window, os_info, prepare_process, receive_links, resources_dir,
    start_text_input, tag_surface, webview_provider, EMOJI_FAMILY, SHORTCUTS,
};

/// Metal and Direct3D 12 can open their device before there is a display
/// handle, so it opens while the window does.
pub(crate) const PREPARE_GPU_EARLY: bool = cfg!(any(target_os = "macos", windows));

/// The system's name, version and processor, as `DeviceInfo` reports them.
pub(crate) struct OsInfo {
    pub(crate) name: String,
    pub(crate) release: String,
    pub(crate) machine: String,
}

/// A folder named by an environment variable, when it is set to an
/// absolute path.
pub(crate) fn env_dir(name: &str) -> Option<std::path::PathBuf> {
    std::env::var_os(name)
        .map(std::path::PathBuf::from)
        .filter(|dir| dir.is_absolute())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_reports_its_name_version_and_folders() {
        let os = os_info();
        assert!(!os.name.is_empty() && !os.release.is_empty() && !os.machine.is_empty());
        assert!(data_dir().is_some_and(|dir| dir.is_absolute()));
        assert!(!EMOJI_FAMILY.is_empty());
    }
}
