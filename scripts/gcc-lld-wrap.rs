use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::{exit, Command};

fn find_sysroot() -> PathBuf {
    if let (Ok(home), Ok(tc)) = (env::var("RUSTUP_HOME"), env::var("RUSTUP_TOOLCHAIN")) {
        let p = PathBuf::from(home).join("toolchains").join(tc);
        if p.exists() {
            return p;
        }
    }
    if let Ok(profile) = env::var("USERPROFILE") {
        let p = PathBuf::from(profile)
            .join(".rustup")
            .join("toolchains")
            .join("stable-x86_64-pc-windows-gnu");
        if p.exists() {
            return p;
        }
    }
    if let Ok(out) = Command::new("rustc").args(["--print", "sysroot"]).output() {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() {
                return PathBuf::from(s);
            }
        }
    }
    eprintln!("gcc-lld-wrap: unable to locate Rust sysroot");
    exit(1);
}

fn decode_rsp(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(&bytes[3..]).into_owned()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

fn split_rsp_args(s: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = s.chars().peekable();
    let mut has_token = false;

    while let Some(c) = chars.next() {
        if c == '\\' {
            let mut bs = 1usize;
            while chars.peek() == Some(&'\\') {
                chars.next();
                bs += 1;
            }
            if chars.peek() == Some(&'"') {
                chars.next();
                for _ in 0..(bs / 2) {
                    cur.push('\\');
                }
                if bs % 2 == 1 {
                    cur.push('"');
                } else {
                    in_quotes = !in_quotes;
                    has_token = true;
                }
            } else {
                for _ in 0..bs {
                    cur.push('\\');
                }
                has_token = true;
            }
        } else if c == '"' {
            in_quotes = !in_quotes;
            has_token = true;
        } else if c.is_whitespace() && !in_quotes {
            if has_token || !cur.is_empty() {
                args.push(std::mem::take(&mut cur));
                has_token = false;
            }
        } else {
            cur.push(c);
            has_token = true;
        }
    }
    if has_token || !cur.is_empty() {
        args.push(cur);
    }
    args
}

fn push_translated(out: &mut Vec<String>, a: &str) {
    if matches!(
        a,
        "-fno-use-linker-plugin"
            | "-m64"
            | "-nostartfiles"
            | "-nodefaultlibs"
            | "-shared-libgcc"
            | "-static-libgcc"
            | "-pthread"
    ) {
        return;
    }
    if a == "-shared" || a == "-mdll" {
        out.push("--shared".into());
        return;
    }
    if a == "-mwindows" {
        out.push("--subsystem".into());
        out.push("windows".into());
        return;
    }
    if a == "-mconsole" {
        out.push("--subsystem".into());
        out.push("console".into());
        return;
    }
    if let Some(rest) = a.strip_prefix("-Wl,") {
        for part in rest.split(',') {
            if !part.is_empty() {
                out.push(part.to_string());
            }
        }
        return;
    }
    if a.starts_with("-fuse-ld=") {
        return;
    }
    out.push(a.to_string());
}

fn main() {
    let sysroot = find_sysroot();
    let target_root = sysroot
        .join("lib")
        .join("rustlib")
        .join("x86_64-pc-windows-gnu");
    let rust_lld = target_root.join("bin").join("rust-lld.exe");
    let lib_self = target_root.join("lib").join("self-contained");

    let mut flat_raw: Vec<String> = Vec::new();
    let mut rsp_path_opt: Option<String> = None;

    for a in env::args().skip(1) {
        if let Some(p) = a.strip_prefix('@') {
            if let Ok(bytes) = fs::read(p) {
                let text = decode_rsp(&bytes);
                flat_raw.extend(split_rsp_args(&text));
                rsp_path_opt = Some(format!("{}.lld.rsp", p));
                continue;
            }
        }
        flat_raw.push(a);
    }

    let mut out_args: Vec<String> = vec![
        "-flavor".into(),
        "gnu".into(),
        "-m".into(),
        "i386pep".into(),
        "-L".into(),
        lib_self.display().to_string(),
    ];

    let is_shared = flat_raw.iter().any(|a| a == "-shared" || a == "-mdll");
    let has_crt = flat_raw.iter().any(|a| a.ends_with("crt2.o"));
    if !has_crt {
        let crt = lib_self.join(if is_shared { "dllcrt2.o" } else { "crt2.o" });
        out_args.push(crt.display().to_string());
    }

    for a in &flat_raw {
        push_translated(&mut out_args, a);
    }

    let st = if let Some(rsp_out) = rsp_path_opt.or_else(|| {
        if out_args.len() > 40 {
            Some(
                env::temp_dir()
                    .join(format!("lld_{}.rsp", std::process::id()))
                    .display()
                    .to_string(),
            )
        } else {
            None
        }
    }) {
        let mut body = String::new();
        for arg in &out_args[2..] {
            let escaped = arg.replace('\\', "\\\\").replace('"', "\\\"");
            body.push('"');
            body.push_str(&escaped);
            body.push_str("\"\n");
        }
        let _ = fs::write(&rsp_out, body);
        let status = Command::new(&rust_lld)
            .arg("-flavor")
            .arg("gnu")
            .arg(format!("@{}", rsp_out))
            .status();
        let _ = fs::remove_file(&rsp_out);
        status
    } else {
        Command::new(&rust_lld).args(&out_args).status()
    };

    match st {
        Ok(s) => exit(s.code().unwrap_or(1)),
        Err(e) => {
            eprintln!("gcc-lld-wrap failed to spawn {:?}: {}", rust_lld, e);
            exit(1);
        }
    }
}
