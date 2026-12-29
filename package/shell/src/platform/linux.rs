//! Linux and the other Unix desktops.

use std::path::{Path, PathBuf};

use winit::platform::wayland::WindowAttributesExtWayland;
use winit::platform::x11::WindowAttributesExtX11;
use winit::window::WindowAttributes;

pub(crate) use super::unix::uname as os_info;
use crate::input::Shortcuts;
use crate::webview::WebContentProvider;

pub(crate) const EMOJI_FAMILY: &str = "Noto Color Emoji";
pub(crate) const SHORTCUTS: Shortcuts = Shortcuts::Pc;

pub(crate) fn prepare_process() {}

/// The package keeps its binary in bin/, beside Resources/.
pub(crate) fn resources_dir(exe_dir: &Path) -> PathBuf {
    exe_dir.join("../Resources")
}

/// Where applications keep their data (the XDG base directories).
pub(crate) fn data_dir() -> Option<PathBuf> {
    super::env_dir("XDG_DATA_HOME").or_else(|| Some(super::env_dir("HOME")?.join(".local/share")))
}

pub(crate) fn start_text_input(_window: &winit::window::Window) {}

/// winit ends the composition itself.
pub(crate) fn discard_composition() {}

/// The system takes a window's pixels as sRGB already.
pub(crate) fn tag_surface(_surface: &wgpu::Surface) {}

/// None is on every distribution: the packager adds Inter.
pub(crate) fn default_font_files() -> Vec<PathBuf> {
    Vec::new()
}

/// Distributions disagree on where it is: the scan of the installed fonts
/// finds it.
pub(crate) fn emoji_font_path() -> Option<PathBuf> {
    None
}

/// Han families to try before cosmic-text's own list.
pub(crate) fn han_families(_locale: &str) -> Option<&'static [&'static str]> {
    None
}

/// No provider yet: a webview paints its background.
pub(crate) fn webview_provider() -> Option<Box<dyn WebContentProvider>> {
    None
}

/// Gives a link this copy was started with to the one already running.
pub(crate) fn hand_over_link(link: &str) -> bool {
    crate::assets::data_dir().is_some_and(|dir| super::instance::hand_over(&dir, link))
}

/// From now on `deliver` gets the links that other copies of the app are
/// started with. The schemes are in the package's <id>.desktop.
pub(crate) fn receive_links(_schemes: &[String], deliver: impl Fn(String) + Send + 'static) {
    let Some(dir) = crate::assets::data_dir() else {
        return;
    };
    if let Err(e) = super::instance::listen(&dir, deliver) {
        log::warn!("links open in a new window: {e}");
    }
}

/// The app's id is the window's app id on Wayland and its class on X11: the
/// desktop finds the package's <id>.desktop by it.
pub(crate) fn identify_window(attributes: WindowAttributes) -> WindowAttributes {
    let id = crate::assets::app_id();
    let attributes = WindowAttributesExtWayland::with_name(attributes, id.clone(), id.clone());
    WindowAttributesExtX11::with_name(attributes, id.clone(), id)
}

/// The Secret Service on the session's D-Bus, where the app's secrets are kept.
#[cfg(feature = "secrets")]
pub(crate) fn credential_store(
) -> keyring_core::Result<std::sync::Arc<keyring_core::CredentialStore>> {
    zbus_secret_service_keyring_store::Store::new()
        .map(|store| -> std::sync::Arc<keyring_core::CredentialStore> { store })
}
