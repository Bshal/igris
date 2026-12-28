// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

fn main() {
    let d = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rerun-if-changed=res/igris.manifest");
    println!("cargo:rerun-if-changed=res/igris.res");
    println!("cargo:rustc-link-arg-bins={d}\\res\\igris.res");
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800"); // Windows parts load from System32 only, never from beside the program
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{d}\\res\\igris.manifest");
}
