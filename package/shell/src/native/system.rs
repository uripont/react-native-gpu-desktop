//! The host's modules about the machine and the window: `DeviceInfo`,
//! `PlatformConstants`, `SourceCode`, `I18nManager`, `Appearance`,
//! `AppState`, `LinkingManager`, `RNGPUApplication` and `RNGPUNetwork`.

use std::cell::{Cell, RefCell};
use std::net::{Ipv4Addr, Ipv6Addr, UdpSocket};
use std::rc::Rc;

use serde_json::{json, Value};

use super::{string_arg, Host, Module};
use crate::platform::os_info;

/// What the window knows and these modules report. The runner keeps it
/// current; a headless run leaves the defaults, so its output does not
/// depend on the machine.
pub(crate) struct SystemState {
    /// Logical width and height, and the scale factor.
    pub(crate) dims: Cell<(f64, f64, f64)>,
    /// `require()`d assets resolve against this URL's folder.
    pub(crate) script_url: RefCell<String>,
    /// The system's color scheme.
    dark: Cell<bool>,
    /// What `Appearance.setColorScheme` asked for, over the system's.
    dark_override: Cell<Option<bool>>,
    /// The language and region the user chose, as `en-US`.
    pub(crate) locale: RefCell<String>,
    /// The link that started the app.
    pub(crate) initial_url: RefCell<Option<String>>,
    focused: Cell<bool>,
    occluded: Cell<bool>,
}

impl Default for SystemState {
    fn default() -> Self {
        Self {
            dims: Cell::new((0.0, 0.0, 1.0)),
            script_url: RefCell::new("file:///app-fabric.hbc".into()),
            dark: Cell::new(false),
            dark_override: Cell::new(None),
            locale: RefCell::new("en-US".into()),
            initial_url: RefCell::default(),
            focused: Cell::new(true),
            occluded: Cell::new(false),
        }
    }
}

impl SystemState {
    /// The payload of `didUpdateDimensions` and of DeviceInfo's constant.
    pub(crate) fn dimensions(&self) -> Value {
        let (width, height, scale) = self.dims.get();
        let metrics = json!({ "width": width, "height": height, "scale": scale, "fontScale": 1 });
        json!({ "window": metrics, "screen": metrics })
    }

    fn color_scheme(&self) -> &'static str {
        if self.dark_override.get().unwrap_or(self.dark.get()) {
            "dark"
        } else {
            "light"
        }
    }

    /// `inactive` without focus and `background` when nothing of the
    /// window shows, as on iOS.
    fn app_state(&self) -> &'static str {
        match (self.occluded.get(), self.focused.get()) {
            (true, _) => "background",
            (false, true) => "active",
            (false, false) => "inactive",
        }
    }

    pub(crate) fn set_dark(&self, dark: bool, host: &Host) {
        self.change_scheme(host, || self.dark.set(dark));
    }

    fn change_scheme(&self, host: &Host, change: impl FnOnce()) {
        let before = self.color_scheme();
        change();
        if self.color_scheme() != before {
            host.emit(
                "appearanceChanged",
                json!({ "colorScheme": self.color_scheme() }),
            );
        }
    }

    pub(crate) fn set_focused(&self, focused: bool, host: &Host) {
        self.change_app_state(host, || self.focused.set(focused));
    }

    pub(crate) fn set_occluded(&self, occluded: bool, host: &Host) {
        self.change_app_state(host, || self.occluded.set(occluded));
    }

    fn change_app_state(&self, host: &Host, change: impl FnOnce()) {
        let before = self.app_state();
        change();
        if self.app_state() != before {
            host.emit(
                "appStateDidChange",
                json!({ "app_state": self.app_state() }),
            );
        }
    }
}

/// `Platform.Version`. Apps and libraries see `Platform.OS` as `ios` and
/// compare this with versions of iOS, so it is one, the same on every
/// desktop: the last whose look needs no native materials ("liquid glass").
/// The system's own version is in `DeviceInfo`.
const IOS_VERSION: &str = "18.0";

pub(super) fn module(name: &str, state: &Rc<SystemState>, host: &Host) -> Option<Module> {
    let state = state.clone();
    Some(match name {
        "DeviceInfo" => {
            let os = os_info();
            Module::new()
                .constant("Dimensions", state.dimensions())
                .constant("systemName", os.name)
                .constant("osVersion", os.release)
                .constant("machine", os.machine)
                .constant("platform", "rngpu-desktop")
        }
        "PlatformConstants" => {
            let os = os_info();
            Module::new()
                .constant("isTesting", false)
                .constant("isDisableAnimations", false)
                .constant("reactNativeVersion", react_native_version())
                .constant("forceTouchAvailable", false)
                .constant("osVersion", IOS_VERSION)
                .constant("systemName", os.name)
                .constant("interfaceIdiom", "desktop")
                .constant("isMacCatalyst", false)
        }
        // For the host's own JavaScript (package/js/libraries).
        "RNGPUApplication" => {
            let app = crate::assets::app_info();
            Module::new()
                .constant("name", app.name)
                .constant("id", app.id)
                .constant("version", app.version)
                .constant("initialURL", json!(*state.initial_url.borrow()))
                .constant("locale", state.locale.borrow().as_str())
                .constant("timeZone", iana_time_zone::get_timezone().ok())
        }
        "RNGPUNetwork" => Module::new().method("isConnected", |_| Ok(is_connected().into())),
        "SourceCode" => Module::new().constant("scriptURL", state.script_url.borrow().as_str()),
        "I18nManager" => {
            let ignored = |_: &[Value]| Ok(Value::Null);
            Module::new()
                .constant("isRTL", false)
                .constant("doLeftAndRightSwapInRTL", true)
                .constant("localeIdentifier", state.locale.borrow().replace('-', "_"))
                .method("allowRTL", ignored)
                .method("forceRTL", ignored)
                .method("swapLeftAndRightInRTL", ignored)
        }
        "Appearance" => {
            let current = state.clone();
            let host = host.clone();
            Module::new()
                .method("getColorScheme", move |_| Ok(json!(current.color_scheme())))
                .method("setColorScheme", move |args| {
                    let wanted = match string_arg(args, 0)? {
                        "dark" => Some(true),
                        "light" => Some(false),
                        // "unspecified": follow the system again.
                        _ => None,
                    };
                    state.change_scheme(&host, || state.dark_override.set(wanted));
                    Ok(Value::Null)
                })
        }
        "AppState" => Module::new()
            .constant("initialAppState", state.app_state())
            .callback("getCurrentAppState", move |_| {
                vec![json!({ "app_state": state.app_state() })]
            }),
        "LinkingManager" => Module::new()
            .promise("openURL", |args, promise| {
                promise.settle(string_arg(args, 0).and_then(open_url).map(|()| Value::Null));
            })
            .promise("canOpenURL", |args, promise| {
                promise.settle(string_arg(args, 0).map(|url| openable(url).into()));
            })
            // Links that come later are `url` events (app/window.rs).
            .promise("getInitialURL", move |_, promise| {
                promise.resolve(json!(*state.initial_url.borrow()));
            })
            .promise("openSettings", |_, promise| {
                promise.reject("a desktop app has no page in the system settings");
            }),
        _ => return None,
    })
}

/// Whether the system may be asked to open `url`. The platform openers
/// also run programs and open files given as plain paths or `file:` URLs,
/// and a URL often comes from content the app only displays, so those are
/// refused.
fn openable(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once(':') else {
        return false;
    };
    // One letter would be a Windows drive.
    scheme.len() > 1
        && !rest.is_empty()
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        && !scheme.eq_ignore_ascii_case("file")
        && !url.chars().any(char::is_control)
}

fn open_url(url: &str) -> Result<(), String> {
    if !openable(url) {
        return Err(format!("not a URL the system can open: {url}"));
    }
    open::that_detached(url).map_err(|e| format!("cannot open {url}: {e}"))
}

/// Whether the system has a route out of this machine. Connecting a UDP
/// socket looks one up and sends nothing; the addresses are the ones
/// reserved for documentation.
fn is_connected() -> bool {
    let v4 = Ipv4Addr::new(192, 0, 2, 1);
    let v6 = Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1);
    let routed = |socket: std::io::Result<UdpSocket>, to: std::net::IpAddr| {
        socket.and_then(|socket| socket.connect((to, 9))).is_ok()
    };
    routed(UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)), v4.into())
        || routed(UdpSocket::bind((Ipv6Addr::UNSPECIFIED, 0)), v6.into())
}

/// `0.86.2` or `0.87.0-rc.1`, from the react-native package the Fabric
/// core was compiled from.
fn react_native_version() -> Value {
    extern "C" {
        fn rngpu_react_native_version() -> *const std::ffi::c_char;
    }
    // SAFETY: the function returns a NUL-terminated string literal.
    let version = unsafe { std::ffi::CStr::from_ptr(rngpu_react_native_version()) };
    parse_version(&version.to_string_lossy())
}

fn parse_version(version: &str) -> Value {
    let (numbers, prerelease) = match version.split_once('-') {
        Some((numbers, prerelease)) => (numbers, Some(prerelease)),
        None => (version, None),
    };
    let mut parts = numbers.split('.').map(|n| n.parse::<u32>().unwrap_or(0));
    let mut next = || parts.next().unwrap_or(0);
    json!({ "major": next(), "minor": next(), "patch": next(), "prerelease": prerelease })
}

#[cfg(test)]
mod tests {
    use super::super::{Message, Modules};
    use super::*;

    #[test]
    fn only_urls_with_a_scheme_other_than_file_are_opened() {
        for url in ["https://example.com", "mailto:a@example.com", "vscode://x"] {
            assert!(openable(url), "{url}");
        }
        for url in [
            "example.com",
            "/bin/sh",
            "C:\\Windows\\notepad.exe",
            "file:///etc/passwd",
            "FILE:///etc/passwd",
            "https:",
            "-a:Calculator",
            "https://a\nb",
            "",
        ] {
            assert!(!openable(url), "{url}");
        }
    }

    #[test]
    fn versions_split_into_the_parts_react_native_reads() {
        assert_eq!(
            parse_version("0.87.0-rc.1"),
            json!({ "major": 0, "minor": 87, "patch": 0, "prerelease": "rc.1" })
        );
        assert_eq!(parse_version("0.86.2")["prerelease"], Value::Null);
    }

    #[test]
    fn scheme_changes_are_announced_once_and_an_override_wins() {
        let modules = Modules::new();
        let (state, host) = (&modules.system, modules.host());
        let scheme = || {
            modules
                .call("Appearance", "getColorScheme", "[]", 0)
                .unwrap()
        };
        state.set_dark(true, host);
        state.set_dark(true, host);
        assert_eq!(scheme().unwrap(), "\"dark\"");
        assert!(matches!(
            modules.next_message(),
            Some(Message::Emit { event, payload })
                if event == "appearanceChanged" && payload["colorScheme"] == "dark"
        ));
        assert!(modules.next_message().is_none());
        modules
            .call("Appearance", "setColorScheme", "[\"light\"]", 0)
            .unwrap();
        assert_eq!(scheme().unwrap(), "\"light\"");
    }

    #[test]
    fn the_app_is_inactive_without_focus_and_in_the_background_when_hidden() {
        let modules = Modules::new();
        let (state, host) = (&modules.system, modules.host());
        assert_eq!(state.app_state(), "active");
        state.set_focused(false, host);
        assert_eq!(state.app_state(), "inactive");
        state.set_occluded(true, host);
        assert_eq!(state.app_state(), "background");
        state.set_occluded(false, host);
        state.set_focused(true, host);
        assert_eq!(state.app_state(), "active");
    }
}
