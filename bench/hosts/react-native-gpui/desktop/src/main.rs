//! Launch point of the benchmark app. The window (title, 800 x 600, not
//! resizable) comes from desktop.json; this file only adds the NativeBench
//! module that writes the marker lines.

mod bench;

rn_gpui_module::include_specs!();

fn main() {
    rn_gpui_autolink::ensure_linked();
    react_native_gpui::register_module(native_bench_module::<bench::Bench>());

    let config = react_native_gpui::DesktopAppConfig::from_env_with_defaults(
        env!("RN_GPUI_APP_NAME"),
        env!("RN_GPUI_APP_ID"),
    );
    react_native_gpui::run_with(config);
}
