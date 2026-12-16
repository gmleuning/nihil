//! Embeds the Windows manifest (modern controls, per-monitor DPI, long paths) and, once
//! it exists, the logo as the program icon. See assets/logo/README.md.

use std::path::Path;

fn main() {
    let target = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    println!("cargo:rerun-if-changed=../../assets/logo/nihil.ico");
    println!("cargo:rerun-if-changed=nihil.manifest");
    if target != "windows" {
        return;
    }
    let out = std::env::var("OUT_DIR").unwrap();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("nihil.manifest");
    let icon = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/logo/nihil.ico");
    let mut rc = String::new();
    // The logo is a placeholder until assets/logo/nihil.ico is added.
    if icon.exists() {
        rc.push_str(&format!(
            "1 ICON \"{}\"\n",
            icon.display().to_string().replace('\\', "/")
        ));
    }
    rc.push_str(&format!(
        "1 24 \"{}\"\n",
        manifest.display().to_string().replace('\\', "/")
    ));
    let rc_path = Path::new(&out).join("nihil.rc");
    std::fs::write(&rc_path, rc).unwrap();
    embed_resource::compile(&rc_path, embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
