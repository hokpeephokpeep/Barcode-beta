use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{exit, Command};

fn find_sysroot() -> Option<PathBuf> {
    if let (Ok(home), Ok(tc)) = (env::var("RUSTUP_HOME"), env::var("RUSTUP_TOOLCHAIN")) {
        let p = PathBuf::from(home).join("toolchains").join(tc);
        if p.exists() {
            return Some(p);
        }
    }
    if let Ok(profile) = env::var("USERPROFILE") {
        let p = PathBuf::from(profile)
            .join(".rustup")
            .join("toolchains")
            .join("stable-x86_64-pc-windows-gnu");
        if p.exists() {
            return Some(p);
        }
    }
    let out = Command::new("rustc").args(["--print", "sysroot"]).output().ok()?;
    if out.status.success() {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !s.is_empty() {
            return Some(PathBuf::from(s));
        }
    }
    None
}

fn ensure_llvm_dlltool(dir: &Path) -> PathBuf {
    let target = dir.join("llvm-dlltool.exe");
    if target.exists() {
        return target;
    }
    if let Some(sysroot) = find_sysroot() {
        let llvm_ar = sysroot
            .join("lib")
            .join("rustlib")
            .join("x86_64-pc-windows-gnu")
            .join("bin")
            .join("llvm-ar.exe");
        if llvm_ar.exists() {
            // Copy via per-process temp file + rename to avoid parallel write-sharing conflicts (os error 32)
            let tmp = dir.join(format!("llvm-dlltool.{}.tmp", std::process::id()));
            if fs::copy(&llvm_ar, &tmp).is_ok() {
                if fs::rename(&tmp, &target).is_err() {
                    let _ = fs::remove_file(&tmp);
                }
            }
        }
    }
    target
}

fn main() {
    let exe = env::current_exe().expect("Failed to resolve dlltool-wrap path");
    let dir = exe.parent().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let llvm_dlltool = ensure_llvm_dlltool(&dir);

    let raw_args: Vec<String> = env::args().skip(1).collect();
    if raw_args.iter().any(|a| a == "--init") {
        if llvm_dlltool.exists() {
            exit(0);
        } else {
            eprintln!("dlltool-wrap --init: llvm-ar.exe not found (run `rustup component add llvm-tools`)");
            exit(1);
        }
    }

    let mut filtered: Vec<String> = Vec::with_capacity(raw_args.len());
    let mut i = 0;
    while i < raw_args.len() {
        let a = &raw_args[i];
        // Strip GNU binutils assembler flags unsupported by llvm-dlltool
        if matches!(
            a.as_str(),
            "-f" | "--as-flags" | "--temp-prefix" | "-t" | "-S" | "--as"
        ) {
            i += 2;
            continue;
        }
        if a.starts_with("--as-flags=") || a.starts_with("--temp-prefix=") || a.starts_with("--as=") {
            i += 1;
            continue;
        }
        filtered.push(a.clone());
        i += 1;
    }

    let status = Command::new(&llvm_dlltool)
        .args(&filtered)
        .status()
        .unwrap_or_else(|e| {
            eprintln!(
                "dlltool-wrap failed to spawn {:?} (ensure `rustup component add llvm-tools` is installed): {}",
                llvm_dlltool, e
            );
            exit(1);
        });
    exit(status.code().unwrap_or(1));
}
