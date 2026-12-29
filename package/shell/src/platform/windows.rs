//! Windows.

use std::path::{Path, PathBuf};

use winit::window::WindowAttributes;

use super::OsInfo;
use crate::input::Shortcuts;
use crate::webview::WebContentProvider;

pub(crate) const EMOJI_FAMILY: &str = "Segoe UI Emoji";
pub(crate) const SHORTCUTS: Shortcuts = Shortcuts::Pc;

/// A GUI program starts with no console and no standard handles. When
/// nothing is redirected and its parent has a console (a terminal), print
/// there, so `--screenshot` runs and logs still show. Redirected output
/// (a pipe or a file) already has its handles.
pub(crate) fn prepare_process() {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(id: u32) -> *mut c_void;
        fn AttachConsole(process_id: u32) -> i32;
    }
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    let missing = |handle: *mut c_void| handle.is_null() || handle as isize == -1;
    // SAFETY: Win32 calls with constant arguments and no pointers passed.
    unsafe {
        if missing(GetStdHandle(STD_OUTPUT_HANDLE)) && missing(GetStdHandle(STD_ERROR_HANDLE)) {
            // Fails harmlessly when the parent has no console (Explorer).
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

/// Beside the executable.
pub(crate) fn resources_dir(exe_dir: &Path) -> PathBuf {
    exe_dir.join("Resources")
}

/// Where applications keep their data.
pub(crate) fn data_dir() -> Option<PathBuf> {
    super::env_dir("LOCALAPPDATA")
}

pub(crate) fn start_text_input(_window: &winit::window::Window) {}

/// winit ends the composition itself.
pub(crate) fn discard_composition() {}

/// The system takes a window's pixels as sRGB already.
pub(crate) fn tag_surface(_surface: &wgpu::Surface) {}

fn system_font(file: &str) -> PathBuf {
    let root = std::env::var_os("SYSTEMROOT").unwrap_or_else(|| "C:\\Windows".into());
    Path::new(&root).join("Fonts").join(file)
}

/// Segoe UI: regular, which an app cannot do without, then semibold, bold
/// and their italics.
pub(crate) fn default_font_files() -> Vec<PathBuf> {
    [
        "segoeui.ttf",
        "seguisb.ttf",
        "segoeuib.ttf",
        "segoeuii.ttf",
        "seguisbi.ttf",
        "segoeuiz.ttf",
    ]
    .map(system_font)
    .to_vec()
}

pub(crate) fn emoji_font_path() -> Option<PathBuf> {
    Some(system_font("seguiemj.ttf"))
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
/// started with. A package has no installer, so the app itself tells Windows
/// at each start which executable opens its schemes, for this user.
pub(crate) fn receive_links(schemes: &[String], deliver: impl Fn(String) + Send + 'static) {
    for scheme in schemes {
        if let Err(e) = register_scheme(scheme) {
            log::warn!("cannot register {scheme}: links: {e}");
        }
    }
    let Some(dir) = crate::assets::data_dir() else {
        return;
    };
    if let Err(e) = super::instance::listen(&dir, deliver) {
        log::warn!("links open in a new window: {e}");
    }
}

fn register_scheme(scheme: &str) -> Result<(), Box<dyn std::error::Error>> {
    let exe = std::env::current_exe()?;
    let class = windows_registry::CURRENT_USER.create(format!("Software\\Classes\\{scheme}"))?;
    class.set_string("", format!("URL:{scheme}"))?;
    class.set_string("URL Protocol", "")?;
    let command = class.create("shell\\open\\command")?;
    command.set_string("", format!("\"{}\" --url \"%1\"", exe.display()))?;
    Ok(())
}

/// Windows knows the app from its executable.
pub(crate) fn identify_window(attributes: WindowAttributes) -> WindowAttributes {
    attributes
}

pub(crate) fn os_info() -> OsInfo {
    #[repr(C)]
    struct OsVersionInfo {
        size: u32,
        major: u32,
        minor: u32,
        build: u32,
        platform: u32,
        service_pack: [u16; 128],
    }
    // GetVersionEx reports 6.2 to an exe without a compatibility manifest;
    // ntdll's RtlGetVersion reports the real version.
    #[link(name = "ntdll")]
    extern "system" {
        fn RtlGetVersion(info: *mut OsVersionInfo) -> i32;
    }
    let mut info = OsVersionInfo {
        size: std::mem::size_of::<OsVersionInfo>() as u32,
        major: 0,
        minor: 0,
        build: 0,
        platform: 0,
        service_pack: [0; 128],
    };
    // SAFETY: `info` is a valid OSVERSIONINFOW with its size field set.
    unsafe { RtlGetVersion(&mut info) };
    // The x64 exe also runs on Arm, where this variable names the machine.
    let machine = std::env::var("PROCESSOR_ARCHITEW6432")
        .or_else(|_| std::env::var("PROCESSOR_ARCHITECTURE"))
        .unwrap_or_default();
    OsInfo {
        name: "Windows".into(),
        release: format!("{}.{}.{}", info.major, info.minor, info.build),
        machine: match machine.as_str() {
            "ARM64" => "arm64".into(),
            "AMD64" => "x86_64".into(),
            _ => "unknown".into(),
        },
    }
}

/// Windows Credential Manager, where the app's secrets are kept.
#[cfg(feature = "secrets")]
pub(crate) fn credential_store(
) -> keyring_core::Result<std::sync::Arc<keyring_core::CredentialStore>> {
    windows_native_keyring_store::Store::new()
        .map(|store| -> std::sync::Arc<keyring_core::CredentialStore> { store })
}
