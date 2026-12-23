use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=src/res/memreduct.ico");
    println!("cargo:rerun-if-changed=bin/memreduct.lng");
    println!("cargo:rerun-if-env-changed=MEMREDUCT_REPOSITORY");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    // Ship UTF-8 once. At runtime we can borrow a section without allocating all locales.
    let raw = include_bytes!("bin/memreduct.lng");
    let units = raw[2..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes(*b))
        .collect::<Vec<_>>();
    let text = String::from_utf16(&units).unwrap();
    let slim = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with(';'))
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(out.join("translations.txt"), slim).unwrap();
    let ico = PathBuf::from("src/res/memreduct.ico")
        .canonicalize()
        .unwrap();
    let rc = out.join("icon.rc");
    fs::write(
        &rc,
        format!(
            "1 ICON \"{}\"\n",
            ico.display()
                .to_string()
                .trim_start_matches(r"\\?\")
                .replace('\\', "/")
        ),
    )
    .unwrap();
    let obj = out.join("icon.obj");
    let sdk = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default())
        .join("Windows Kits/10/bin");
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "x86_64" => "X64",
        "x86" => "X86",
        "aarch64" => "ARM64",
        _ => return,
    };
    let compiler = fs::read_dir(sdk)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|p| p.path().join("x64/rc.exe"))
        .filter(|p| p.exists())
        .max();
    let res = out.join("icon.res");
    let cvt = PathBuf::from(env::var_os("SystemRoot").unwrap_or_default())
        .join("Microsoft.NET/Framework64/v4.0.30319/cvtres.exe");
    let ok = if let Some(rc_exe) = compiler.filter(|_| cvt.is_file()) {
        Command::new(rc_exe)
            .args(["/nologo", "/fo"])
            .arg(&res)
            .arg(rc)
            .status()
            .is_ok_and(|s| s.success())
            && Command::new(cvt)
                .args([
                    "/nologo",
                    &format!("/machine:{arch}"),
                    &format!("/out:{}", obj.display()),
                ])
                .arg(res)
                .status()
                .is_ok_and(|s| s.success())
    } else {
        Command::new("windres")
            .arg(rc)
            .arg("-O")
            .arg("coff")
            .arg("-o")
            .arg(&obj)
            .status()
            .is_ok_and(|s| s.success())
    };
    if ok {
        println!("cargo:rustc-link-arg-bin=memreduct={}", obj.display());
        println!("cargo:rustc-cfg=embedded_icon");
    } else {
        println!("cargo:warning=Install Windows SDK or windres for Explorer icon");
    }
    println!("cargo:rustc-check-cfg=cfg(embedded_icon)");
}
