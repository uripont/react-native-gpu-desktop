//! Compiles the Hermes C ABI shim and tells cargo how to link Hermes, the
//! Fabric core (built separately, see package/fabric) and their
//! dependencies.
//!
//! Inputs (all optional environment variables):
//!   RNGPU_REFERENCES_DIR   where Hermes and glog live (default: ./references,
//!                          or ~/.cache/rngpu when installed in node_modules)
//!   RNGPU_HERMES_SRC       Hermes source checkout (default: $REFERENCES/hermes)
//!   RNGPU_HERMES_BUILD     Hermes build tree (default: $REFERENCES/hermes-build)
//!   RNGPU_HERMES_FULL      link the full VM instead of the bytecode-only one
//!   RNGPU_FABRIC_BUILD     Fabric CMake build tree (default: package/fabric/build)
//!   RNGPU_HOMEBREW_PREFIX, RNGPU_GLOG_STATIC   macOS static dependencies
//!   RNGPU_VCPKG_INSTALLED  Windows vcpkg installed tree

use std::path::{Path, PathBuf};

/// Prints a fix-oriented error and fails the build. A build script has no
/// caller to return to, and cargo shows this stderr when it fails.
fn fail(message: &str) -> ! {
    eprintln!("\nerror: {message}\n");
    std::process::exit(1);
}

/// Linker arguments reach only this package's own binaries. Embedders
/// link the shell into their binary, so the same list is also published as
/// `links` metadata: their build script reads DEP_RNGPU_SHELL_LINK_ARGS
/// (separated by U+001F) and re-emits each one.
#[derive(Default)]
struct LinkArgs(Vec<String>);

impl LinkArgs {
    fn add(&mut self, arg: impl Into<String>) {
        let arg = arg.into();
        println!("cargo:rustc-link-arg={arg}");
        self.0.push(arg);
    }
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

/// Hermes and glog, sources and builds: RNGPU_REFERENCES_DIR, else
/// references/ in a checkout, else (installed in an app's node_modules) the
/// per-user cache every app shares. package/tools/paths.mjs has the same rule.
fn references_dir(repo_root: &Path) -> PathBuf {
    if let Some(dir) = env_path("RNGPU_REFERENCES_DIR") {
        return dir;
    }
    let installed = repo_root
        .components()
        .any(|part| part.as_os_str() == "node_modules");
    match env_path("HOME").filter(|_| installed) {
        Some(home) => home.join(".cache/rngpu"),
        None => repo_root.join("references"),
    }
}

fn main() {
    let manifest = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"),
    );
    let repo_root = manifest.join("../..");
    let references = references_dir(&repo_root);
    println!("cargo:rerun-if-env-changed=RNGPU_REFERENCES_DIR");
    let hermes_src = env_path("RNGPU_HERMES_SRC").unwrap_or_else(|| references.join("hermes"));
    let hermes_build =
        env_path("RNGPU_HERMES_BUILD").unwrap_or_else(|| references.join("hermes-build"));

    println!("cargo:rerun-if-changed=src/hermes/shim.cpp");
    println!("cargo:rerun-if-changed=src/hermes/unicode.cpp");
    println!("cargo:rerun-if-env-changed=RNGPU_HERMES_SRC");
    println!("cargo:rerun-if-env-changed=RNGPU_HERMES_BUILD");
    // Headers are needed even for cargo check. Fail with the fix, not
    // the C++ compiler's missing-include error.
    if !hermes_src.join("API/hermes/hermes.h").exists() {
        fail(&format!(
            "Hermes source not found: {} has no API/hermes/hermes.h.\n\
             \n\
             Fix, either way:\n\
             \x20 - run package/tools/ensure-hermes.sh: it fetches Hermes at the revision this repository\n\
             \x20   pins into ~/.cache/rngpu and prints the path; then\n\
             \x20     export RNGPU_HERMES_SRC=\"$(package/tools/ensure-hermes.sh)\"\n\
             \x20 - or run package/tools/build-hermes.sh: it clones the same revision into\n\
             \x20   $RNGPU_REFERENCES_DIR/hermes (default: references/hermes) and builds it, which\n\
             \x20   this build finds without any variable.\n\
             Looked in $RNGPU_HERMES_SRC, else $RNGPU_REFERENCES_DIR/hermes.",
            hermes_src.display()
        ));
    }

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_macos = target_os == "macos";
    let target_windows = target_os == "windows";
    if target_windows {
        // Hermes and vcpkg's libraries use the static CRT (/MT); a shell
        // on the DLL CRT fails to link against them (LNK2038).
        let features = std::env::var("CARGO_CFG_TARGET_FEATURE").unwrap_or_default();
        if !features.split(',').any(|f| f == "crt-static") {
            fail(
                "build the Windows shell with the static CRT: pass `-C target-feature=+crt-static` \
                 in RUSTFLAGS (package/.cargo/config.toml sets it unless RUSTFLAGS overrides it)",
            );
        }
    }

    // unicode.cpp uses Hermes's own headers. They include a file that
    // Hermes's build writes and that says nothing they need here, so a
    // checkout without a build (enough for `cargo check`) gets an empty one.
    let generated = PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default());
    let llvm_config = generated.join("llvh/Config/llvm-config.h");
    if let Err(e) = std::fs::create_dir_all(llvm_config.parent().unwrap_or(&generated))
        .and_then(|()| std::fs::write(&llvm_config, ""))
    {
        fail(&format!("cannot write {}: {e}", llvm_config.display()));
    }

    let mut shim = cc::Build::new();
    shim.cpp(true)
        .std("c++17")
        .file("src/hermes/shim.cpp")
        .file("src/hermes/unicode.cpp")
        .include(hermes_src.join("API"))
        .include(hermes_src.join("API/jsi"))
        .include(hermes_src.join("public"))
        .include(hermes_src.join("include"))
        .include(hermes_src.join("external/llvh/include"))
        .include(hermes_src.join("external/llvh/gen/include"))
        .include(&generated);
    if target_windows {
        // MSVC has RTTI on by default but C++ exceptions off.
        shim.flag("/EHsc");
    } else {
        shim.flag_if_supported("-fexceptions")
            .flag_if_supported("-frtti");
    }
    // The development loop's host functions (shim.cpp, dev.rs) are compiled
    // only with the feature, so a release shim has none of them.
    if std::env::var_os("CARGO_FEATURE_DEV").is_some() {
        shim.define("RNGPU_DEV", None);
    }
    shim.compile("rngpu_hermes_shim");

    let mut link_args = LinkArgs::default();
    if target_macos {
        println!("cargo:rustc-link-lib=c++");
        link_args.add("-framework");
        link_args.add("CoreFoundation");
        link_args.add("-Wl,-dead_strip");
    } else if target_windows {
        // The C++ runtime comes with the static CRT. Hermes takes
        // timeBeginPeriod from winmm.
        println!("cargo:rustc-link-lib=dylib=winmm");
        // The main thread runs JS, Fabric and Yoga, which recurse: give it
        // the 8 MB it has on macOS and Linux rather than MSVC's 1 MB.
        link_args.add("/STACK:8388608");
    } else {
        // GCC's LTO plugin needs GNU ld. Keep the final link at Fabric's -Os.
        link_args.add("-fuse-ld=bfd");
        link_args.add("-flto=4");
        link_args.add("-Os");
        // Hermes and RN use 16-byte atomics. Both runtimes go last.
        link_args.add("-lstdc++");
        link_args.add("-latomic");
        link_args.add("-Wl,--gc-sections");
        // glibc 2.36 and later can load packed relative relocations.
        link_args.add("-Wl,-z,pack-relative-relocs");
    }

    link_fabric(
        &repo_root,
        &references,
        target_macos,
        target_windows,
        &mut link_args,
    );
    // After what uses it: linkers read static libraries in order.
    link_hermes(&hermes_build, target_windows);

    println!("cargo:link_args={}", link_args.0.join("\u{1f}"));
}

// Keep the Linux archives intact and in link order so GCC can read
// the index of Fabric's LTO objects.
fn link_static(name: &str) {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo:rustc-link-lib=static:-bundle={name}");
    } else {
        println!("cargo:rustc-link-lib=static={name}");
    }
}

/// Links the Hermes VM and JSI.
fn link_hermes(hermes_build: &Path, target_windows: bool) {
    println!(
        "cargo:rustc-link-search=native={}",
        hermes_build.join("lib").display()
    );
    println!(
        "cargo:rustc-link-search=native={}",
        hermes_build.join("jsi").display()
    );
    println!(
        "cargo:rustc-link-search=native={}",
        hermes_build
            .join("external/boost/boost_1_86_0/libs/context")
            .display()
    );
    // The lean VM drops the source compiler chain (bytecode-only, which
    // is all this shell ever ships: bundle.mjs always emits .hbc). It is
    // roughly half the archive size. Set RNGPU_HERMES_FULL=1 to link the
    // full VM (needed only to eval plain .js at runtime).
    println!("cargo:rerun-if-env-changed=RNGPU_HERMES_FULL");
    let lean = hermes_build.join(if target_windows {
        "lib/hermesvmlean_a.lib"
    } else {
        "lib/libhermesvmlean_a.a"
    });
    if std::env::var_os("RNGPU_HERMES_FULL").is_none() && lean.exists() {
        println!("cargo:rerun-if-changed={}", lean.display());
        link_static("hermesvmlean_a");
    } else {
        link_static("hermesvm_a");
        let full = hermes_build.join(if target_windows {
            "lib/hermesvm_a.lib"
        } else {
            "lib/libhermesvm_a.a"
        });
        if !full.exists() {
            // Not fatal: cargo check and clippy never link.
            println!(
                "cargo:warning=Hermes VM library not found in {}; linking will fail. Run \
                 package/tools/build-hermes.sh (it builds into $RNGPU_REFERENCES_DIR/hermes-build), or \
                 set RNGPU_HERMES_BUILD to an existing Hermes build tree.",
                hermes_build.join("lib").display()
            );
        }
    }
    link_static("jsi");
    link_static("boost_context");
}

/// Links the Fabric core (see package/fabric, built separately with CMake
/// by package/tools/build-app.mjs) and its C++ dependencies.
fn link_fabric(
    repo_root: &Path,
    references: &Path,
    target_macos: bool,
    target_windows: bool,
    link_args: &mut LinkArgs,
) {
    let fabric_build =
        env_path("RNGPU_FABRIC_BUILD").unwrap_or_else(|| repo_root.join("package/fabric/build"));
    println!("cargo:rustc-link-search=native={}", fabric_build.display());
    println!(
        "cargo:rustc-link-search=native={}",
        fabric_build.join("yoga-build/yoga").display()
    );
    let fabric_lib = fabric_build.join(if target_windows {
        "rngpu_fabric.lib"
    } else {
        "librngpu_fabric.a"
    });
    println!("cargo:rerun-if-changed={}", fabric_lib.display());
    println!("cargo:rerun-if-env-changed=RNGPU_FABRIC_BUILD");
    if !fabric_lib.exists() {
        // Not fatal: cargo check and clippy never link.
        println!(
            "cargo:warning=Fabric core not found at {}; linking will fail. Build it with \
             dev/build-desktop-macos.sh (or dev/build-desktop-linux.sh), which runs CMake \
             on package/fabric, or set RNGPU_FABRIC_BUILD to an existing build directory.",
            fabric_lib.display()
        );
    }
    link_static("rngpu_fabric");
    link_static("yogacore");
    if target_macos {
        // Static folly + friends: the app ships self-contained (no
        // bundled dylibs) and -dead_strip keeps only the objects Fabric
        // pulls in. glog has no Homebrew static build;
        // package/tools/build-glog.sh makes one.
        println!("cargo:rerun-if-env-changed=RNGPU_GLOG_STATIC");
        let glog_a = env_path("RNGPU_GLOG_STATIC")
            .unwrap_or_else(|| references.join("glog-build/libglog.a"));
        for (formula, archive) in [
            ("folly", "libfolly.a"),
            ("fmt", "libfmt.a"),
            ("double-conversion", "libdouble-conversion.a"),
        ] {
            link_args.add(homebrew_archive(formula, archive).display().to_string());
        }
        if !glog_a.exists() {
            // Not fatal: cargo check and clippy never link.
            println!(
                "cargo:warning=static glog not found at {}; linking will fail. Run \
                 package/tools/build-glog.sh (Homebrew ships only the dylib; this builds libglog.a into \
                 $RNGPU_REFERENCES_DIR/glog-build), or set RNGPU_GLOG_STATIC to an existing \
                 libglog.a.",
                glog_a.display()
            );
        }
        link_args.add(glog_a.display().to_string());
    } else if target_windows {
        // vcpkg's static libraries, triplet <arch>-windows-static-release
        // (static CRT, release only); link.exe takes from them only the
        // objects Fabric references. Not VCPKG_ROOT: the VS developer
        // environment points that at VS's own vcpkg.
        let triplet = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
            Ok("aarch64") => "arm64-windows-static-release",
            _ => "x64-windows-static-release",
        };
        let vcpkg = env_path("RNGPU_VCPKG_INSTALLED")
            .unwrap_or_else(|| Path::new("C:/vcpkg/installed").join(triplet));
        println!("cargo:rerun-if-env-changed=RNGPU_VCPKG_INSTALLED");
        println!(
            "cargo:rustc-link-search=native={}",
            vcpkg.join("lib").display()
        );
        for lib in ["folly", "glog", "gflags_static", "fmt", "double-conversion"] {
            println!("cargo:rustc-link-lib=static={lib}");
        }
    } else {
        println!("cargo:rustc-link-search=native=/usr/local/lib");
        for lib in ["folly", "glog", "gflags", "fmt", "double-conversion"] {
            link_static(lib);
        }
    }
}

/// Locates `lib/<archive>` of a Homebrew formula without assuming where
/// Homebrew lives (Apple Silicon `/opt/homebrew`, Intel `/usr/local`, or a
/// custom prefix). In order: `RNGPU_HOMEBREW_PREFIX` (the Homebrew root,
/// holding `opt/<formula>`), `brew --prefix <formula>`, `HOMEBREW_PREFIX`
/// (set by `brew shellenv`), then the two default roots.
fn homebrew_archive(formula: &str, archive: &str) -> PathBuf {
    println!("cargo:rerun-if-env-changed=RNGPU_HOMEBREW_PREFIX");
    println!("cargo:rerun-if-env-changed=HOMEBREW_PREFIX");
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(root) = env_path("RNGPU_HOMEBREW_PREFIX") {
        candidates.push(root.join("opt").join(formula));
    } else {
        if let Ok(out) = std::process::Command::new("brew")
            .args(["--prefix", formula])
            .output()
        {
            let prefix = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if out.status.success() && !prefix.is_empty() {
                candidates.push(PathBuf::from(prefix));
            }
        }
        if let Some(root) = env_path("HOMEBREW_PREFIX") {
            candidates.push(root.join("opt").join(formula));
        }
        for root in ["/opt/homebrew", "/usr/local"] {
            candidates.push(PathBuf::from(root).join("opt").join(formula));
        }
    }
    let archives: Vec<PathBuf> = candidates
        .into_iter()
        .map(|prefix| prefix.join("lib").join(archive))
        .collect();
    if let Some(found) = archives.iter().find(|p| p.exists()) {
        return found.clone();
    }
    fail(&format!(
        "{archive} not found (Homebrew formula `{formula}`). Run `brew install {formula}`, or set \
         RNGPU_HOMEBREW_PREFIX to the Homebrew root (the directory holding opt/{formula}). Tried: {}",
        archives
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    ));
}
