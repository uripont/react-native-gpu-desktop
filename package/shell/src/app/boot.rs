//! Boot sequence shared by every runner: start the Hermes runtime and the
//! Fabric host, evaluate the bundle, start the surface, wait for the first
//! mount. No windowing or GPU code here.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::fabric::{FabricHost, ROOT_TAG};
use crate::hermes::JsRuntime;
use crate::native::Modules;
use crate::paint::painter::Painter;

/// The window an app gets that asks for no size of its own.
pub(crate) const SIZE: (f64, f64) = (1024.0, 720.0);

/// Log a fatal runner error and end the process with status 1. Runners
/// use this where they cannot continue, in place of a panic: a release
/// build aborts on panic, and the message is what the user gets.
pub(crate) fn fatal(msg: impl std::fmt::Display) -> ! {
    log::error!("{msg}");
    std::process::exit(1)
}

// Field order is drop order: the Fabric host must stop (surface teardown
// talks to the JSI runtime) before the Hermes runtime is destroyed.
pub(crate) struct Shared {
    pub(crate) fabric: FabricHost,
    pub(crate) rt: JsRuntime,
    pub(crate) painter: Painter,
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
}

/// Boot the Fabric runtime against a surface: start the host, let the
/// runner `prepare` the native modules and report dimensions before eval
/// (apps read both at import time), evaluate the bundle, and start the
/// surface. Shared by every runner.
pub(crate) fn boot(
    bundle: &'static [u8],
    font_system: Rc<RefCell<cosmic_text::FontSystem>>,
    w: f64,
    h: f64,
    scale: f64,
    prepare: impl FnOnce(&Modules),
) -> Result<(JsRuntime, FabricHost), String> {
    let rt = JsRuntime::new_without_eval();
    let fabric = FabricHost::start(&rt, font_system);
    prepare(rt.modules());
    let system = &rt.modules().system;
    system.dims.set((w, h, scale));
    // require()d assets resolve against the directory of RN's
    // SourceCode.scriptURL, so point it at the bundle. Only the
    // directory is ever read (resolveAssetSource truncates at the last
    // slash), which is why the file component is a placeholder: the
    // base dir is the bundle's own directory, set by whichever runner
    // read it. Without one the host keeps its default and asset
    // requires stay unresolvable.
    // A development bundle names its own URL, the dev server's (dev.rs).
    #[cfg(feature = "dev")]
    let dev_url = crate::dev::bundle_url();
    #[cfg(not(feature = "dev"))]
    let dev_url: Option<String> = None;
    if let Some(url) = dev_url {
        *system.script_url.borrow_mut() = url;
    } else if let Some(dir) = crate::assets::base_dir() {
        *system.script_url.borrow_mut() = crate::file_url::of(&dir.join("bundle.hbc"));
    }
    // Eval defines RN$AppRegistry; surface start then invokes it.
    rt.eval(bundle)?;
    fabric.start_surface(w, h, scale);
    rt.finish_turn();
    Ok((rt, fabric))
}

/// Pump until the first mount commit exists. Zero-delay timers from
/// React's scheduler may carry it, so evaluation alone is not enough.
pub(crate) fn wait_mount(rt: &JsRuntime, fabric: &FabricHost) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !fabric.state.borrow().nodes.contains_key(&ROOT_TAG) {
        if Instant::now() > deadline {
            return Err("app produced no mount within 5s".into());
        }
        rt.pump();
        rt.finish_turn();
        std::thread::sleep(Duration::from_millis(1));
    }
    Ok(())
}
