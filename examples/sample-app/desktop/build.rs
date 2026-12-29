//! Cargo applies `rustc-link-arg` only to the declaring package's binaries,
//! so the shell's linker arguments (published as `links` metadata) are
//! re-emitted here. See docs/embedding.md, "Linker arguments".

fn main() {
    if let Ok(args) = std::env::var("DEP_RNGPU_SHELL_LINK_ARGS") {
        for arg in args.split('\u{1f}').filter(|a| !a.is_empty()) {
            println!("cargo:rustc-link-arg={arg}");
        }
    }
}
