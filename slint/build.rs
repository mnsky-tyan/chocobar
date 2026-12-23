use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Core parts shared with native/build.sh and linux/build.sh.
/// Relative order must stay a subsequence of native/build.sh's authoritative PARTS list.
const CORE_PARTS: &[&str] = &[
    "native/src/chocobar.c",
    "native/src/p_utils.c",
    "native/src/p_svg.c",
    "native/src/p_subs.c",
    "native/src/p_tokens.c",
    "native/src/p_agg.c",
];

fn verify_parts_subsequence(repo_root: &Path) {
    let native_build = fs::read_to_string(repo_root.join("native/build.sh"))
        .expect("read native/build.sh for PARTS drift guard");
    let mut in_parts = false;
    let mut native_parts = Vec::new();
    for line in native_build.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("PARTS=(") {
            in_parts = true;
            continue;
        }
        if in_parts {
            if trimmed == ")" {
                break;
            }
            if trimmed.starts_with("src/") && trimmed.ends_with(".c") {
                native_parts.push(format!("native/{trimmed}"));
            }
        }
    }

    let mut prev: isize = -1;
    for part in CORE_PARTS {
        let idx = native_parts
            .iter()
            .position(|p| p == part)
            .unwrap_or_else(|| panic!("FATAL: {part} is not in native/build.sh PARTS"));
        assert!(
            idx as isize > prev,
            "FATAL: {part} is out of order relative to native/build.sh PARTS"
        );
        prev = idx as isize;
    }
}

fn assemble_core_tu(repo_root: &Path, out_path: &Path) {
    let base = fs::read_to_string(repo_root.join("native/src/chocobar.c"))
        .expect("read native/src/chocobar.c");
    let utils = fs::read_to_string(repo_root.join("native/src/p_utils.c"))
        .expect("read native/src/p_utils.c");
    let marker = "// --------------------------------------------------------------- config ----";
    assert!(
        base.contains(marker),
        "config marker not found in native/src/chocobar.c"
    );

    let mut full = base.replacen(marker, &format!("{utils}\n{marker}"), 1);
    for part in CORE_PARTS.iter().skip(2) {
        let text = fs::read_to_string(repo_root.join(part))
            .unwrap_or_else(|e| panic!("read {part}: {e}"));
        full.push('\n');
        full.push_str(&text);
    }

    for hdr in [
        "<initguid.h>",
        "<windows.h>",
        "<windowsx.h>",
        "<dwmapi.h>",
        "<pdh.h>",
        "<shellapi.h>",
        "<mmdeviceapi.h>",
        "<endpointvolume.h>",
        "<tlhelp32.h>",
        "<winhttp.h>",
        "<winsock2.h>",
        "<iphlpapi.h>",
        "<ws2tcpip.h>",
    ] {
        full = full.replace(&format!("#include {hdr}"), "#include \"chocobar_core.h\"");
    }
    full = full.replacen(
        "#include <stdio.h>",
        "#include \"chocobar_core.h\"\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>",
        1,
    );

    fs::write(out_path, full).expect("write assembled core_tu.c");
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let repo_root = manifest_dir.parent().expect("slint/ sits inside repo root");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());

    println!("cargo:rerun-if-changed=ui/app.slint");
    println!("cargo:rerun-if-changed=ui/bar.slint");
    println!("cargo:rerun-if-changed=ui/menu.slint");
    println!("cargo:rerun-if-changed=ui/dash.slint");
    println!("cargo:rerun-if-changed=ui/subs.slint");
    println!("cargo:rerun-if-changed=assets/ComicNeue-Regular.otf");
    println!("cargo:rerun-if-changed=assets/ComicNeue-Bold.otf");
    println!("cargo:rerun-if-changed=src/c_bridge.c");
    println!("cargo:rerun-if-changed=../native/build.sh");
    for part in CORE_PARTS {
        println!("cargo:rerun-if-changed=../{part}");
    }
    println!("cargo:rerun-if-changed=../native/src/chocobar_core.h");
    println!("cargo:rerun-if-changed=../native/src/svg_geometry.h");
    println!("cargo:rerun-if-changed=../native/src/subs_types.h");
    println!("cargo:rerun-if-changed=../native/src/version.h");
    println!("cargo:rerun-if-changed=../macos/src/adapter.m");
    println!("cargo:rerun-if-changed=../linux/src/p_metrics_linux.c");
    println!("cargo:rerun-if-changed=../linux/src/geomdbus.c");
    println!("cargo:rerun-if-changed=../linux/src/selfheal.c");
    println!("cargo:rerun-if-changed=../linux/src/geomwatch.js.inc");

    // Compile Slint UI files.
    let slint_cfg = slint_build::CompilerConfiguration::new()
        .with_style("fluent-light".into());
    slint_build::compile_with_config("ui/app.slint", slint_cfg)
        .expect("compile ui/app.slint");

    verify_parts_subsequence(repo_root);
    let core_tu = out_dir.join("core_tu.c");
    assemble_core_tu(repo_root, &core_tu);

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();

    // Shared core TU (same unused suppressions as linux/build.sh).
    let mut core_cc = cc::Build::new();
    core_cc
        .file(&core_tu)
        .define("CHOCOBAR_PORTABLE", Some("1"))
        .include(repo_root.join("native/src"))
        .include(repo_root.join("native/vendor"))
        .include(repo_root.join("linux/src"))
        .flag_if_supported("-Wall")
        .flag_if_supported("-Wextra")
        .flag_if_supported("-Wno-unused-parameter")
        .flag_if_supported("-Wno-unused-function")
        .flag_if_supported("-Wno-unused-variable")
        .compile("chocobar_core");

    // Thin adapter + bridge + OS modules.
    let mut bridge_cc = cc::Build::new();
    bridge_cc
        .file(manifest_dir.join("src/c_bridge.c"))
        .define("CHOCOBAR_PORTABLE", Some("1"))
        .include(repo_root.join("native/src"))
        .include(repo_root.join("native/vendor"))
        .include(repo_root.join("linux/src"))
        .flag_if_supported("-Wall")
        .flag_if_supported("-Wextra")
        .flag_if_supported("-Wno-unused-parameter");

    if target_os == "linux" {
        // macos/src/adapter.m is pure C (proven on every build with -x c).
        let mut adapter_cc = cc::Build::new();
        adapter_cc
            .file(repo_root.join("macos/src/adapter.m"))
            .flag("-x")
            .flag("c")
            .define("CHOCOBAR_PORTABLE", Some("1"))
            .include(repo_root.join("native/src"))
            .include(repo_root.join("native/vendor"))
            .include(repo_root.join("linux/src"))
            .flag_if_supported("-Wall")
            .flag_if_supported("-Wno-unused-parameter")
            .compile("chocobar_adapter");

        bridge_cc
            .file(repo_root.join("linux/src/p_metrics_linux.c"))
            .file(repo_root.join("linux/src/geomdbus.c"))
            .file(repo_root.join("linux/src/selfheal.c"))
            .include("/usr/include/dbus-1.0")
            .include("/usr/lib/x86_64-linux-gnu/dbus-1.0/include");

        println!("cargo:rustc-link-lib=X11");
        println!("cargo:rustc-link-lib=Xrender");
        println!("cargo:rustc-link-lib=Xfixes");
        println!("cargo:rustc-link-lib=Xcursor");
        println!("cargo:rustc-link-lib=dbus-1");
        println!("cargo:rustc-link-lib=curl");
        println!("cargo:rustc-link-lib=m");
        println!("cargo:rustc-link-lib=pthread");
    }

    bridge_cc.compile("chocobar_bridge");
}
