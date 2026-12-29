//! The stock shell binary. All of it lives in the library (lib.rs), so an
//! embedding application can link the same shell into its own binary.

// On Windows the shell is a GUI program, so opening the app opens no
// console window; started from a terminal it prints there instead (see
// attach_parent_console).
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    rngpu_shell::run();
}
