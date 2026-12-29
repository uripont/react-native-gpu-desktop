//! macOS.

mod accessibility;
mod links;
mod text_input;
pub(super) mod window;
#[cfg(feature = "webview-system")]
mod wkwebview;

use std::path::{Path, PathBuf};

use winit::window::WindowAttributes;

use super::OsInfo;
use crate::input::Shortcuts;
use crate::webview::WebContentProvider;

pub(crate) const EMOJI_FAMILY: &str = "Apple Color Emoji";
pub(crate) const SHORTCUTS: Shortcuts = Shortcuts::Mac;

pub(crate) fn prepare_process() {}

/// Contents/Resources, beside the bundle's Contents/MacOS.
pub(crate) fn resources_dir(exe_dir: &Path) -> PathBuf {
    exe_dir.join("../Resources")
}

/// Where applications keep their data.
pub(crate) fn data_dir() -> Option<PathBuf> {
    Some(super::env_dir("HOME")?.join("Library/Application Support"))
}

/// Tells the input method that what it was composing is gone. winit forgets
/// it on its own side only, and the method would bring it back with the
/// next key.
pub(crate) fn discard_composition() {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    // SAFETY: AppKit's documented selectors, on the main thread, where the
    // window runs. The context is null when no text view is active, and is
    // not kept.
    unsafe {
        let context: *mut AnyObject = msg_send![class!(NSTextInputContext), currentInputContext];
        if !context.is_null() {
            let () = msg_send![context, discardMarkedText];
        }
    }
}

pub(crate) use text_input::start_text_input;

/// Says that the window's pixels are sRGB. wgpu leaves its Metal layer
/// without a colour space, and macOS then shows the values as the display's
/// own: too saturated on a wide-gamut one. Each configure clears it again.
pub(crate) fn tag_surface(surface: &wgpu::Surface) {
    use objc2_core_graphics::{kCGColorSpaceSRGB, CGColorSpace};
    // SAFETY: the layer is only given a property, which the surface does not
    // read back; the name is a constant of CoreGraphics.
    unsafe {
        if let Some(surface) = surface.as_hal::<wgpu::hal::api::Metal>() {
            let srgb = CGColorSpace::with_name(Some(kCGColorSpaceSRGB));
            surface.render_layer().lock().setColorspace(srgb.as_deref());
        }
    }
}

/// San Francisco. The first is the one an app cannot do without.
pub(crate) fn default_font_files() -> Vec<PathBuf> {
    vec![
        "/System/Library/Fonts/SFNS.ttf".into(),
        "/System/Library/Fonts/SFNSItalic.ttf".into(),
    ]
}

pub(crate) fn emoji_font_path() -> Option<PathBuf> {
    Some("/System/Library/Fonts/Apple Color Emoji.ttc".into())
}

/// Han families to try before cosmic-text's own list: since macOS 15
/// PingFang, the usual one, is not in a font folder.
pub(crate) fn han_families(locale: &str) -> Option<&'static [&'static str]> {
    locale
        .starts_with("zh")
        .then_some(&["PingFang SC", "Hiragino Sans GB", "Heiti SC"])
}

/// WKWebView, when the `webview-system` feature compiles it in.
pub(crate) fn webview_provider() -> Option<Box<dyn WebContentProvider>> {
    #[cfg(feature = "webview-system")]
    return Some(Box::new(wkwebview::WkWebViewProvider::new()));
    #[cfg(not(feature = "webview-system"))]
    None
}

/// The system gives a link to the running app itself.
pub(crate) fn hand_over_link(_link: &str) -> bool {
    false
}

/// From now on `deliver` gets the links of the schemes in the bundle's
/// Info.plist.
pub(crate) fn receive_links(_schemes: &[String], deliver: impl Fn(String) + Send + 'static) {
    links::receive(deliver);
}

/// macOS knows the app from its bundle.
pub(crate) fn identify_window(attributes: WindowAttributes) -> WindowAttributes {
    attributes
}

/// macOS and its own version, which `uname` gives as Darwin and the
/// kernel's.
pub(crate) fn os_info() -> OsInfo {
    let mut info = super::unix::uname();
    let mut version = [0u8; 32];
    let mut length = version.len();
    // SAFETY: the name is a C string, and the kernel writes at most `length`
    // bytes, the size of the buffer.
    let failed = unsafe {
        libc::sysctlbyname(
            c"kern.osproductversion".as_ptr(),
            version.as_mut_ptr().cast(),
            &mut length,
            std::ptr::null_mut(),
            0,
        )
    } != 0;
    let version = std::ffi::CStr::from_bytes_until_nul(&version).unwrap_or_default();
    if !failed {
        info.release = version.to_string_lossy().into_owned();
    }
    info.name = "macOS".into();
    info
}

/// The user's Keychain, where the app's secrets are kept.
#[cfg(feature = "secrets")]
pub(crate) fn credential_store(
) -> keyring_core::Result<std::sync::Arc<keyring_core::CredentialStore>> {
    apple_native_keyring_store::keychain::Store::new()
        .map(|store| -> std::sync::Arc<keyring_core::CredentialStore> { store })
}
