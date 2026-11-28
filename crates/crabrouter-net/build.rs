use std::env;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let mut stdout = std::io::stdout();
    let _ = writeln!(stdout, "cargo:rerun-if-changed=ebpf/crabrouter_tcx.bpf.c");
    let _ = writeln!(stdout, "cargo:rerun-if-env-changed=CRABROUTER_REQUIRE_EBPF");

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap_or_else(|_| "target".to_string()));
    let out_obj = out_dir.join("crabrouter_tcx.bpf.o");
    let src = PathBuf::from("ebpf/crabrouter_tcx.bpf.c");

    let target_arch =
        env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| env::consts::ARCH.to_string());
    let arch_inc = format!("-I/usr/include/{target_arch}-linux-gnu");
    let require_ebpf = env::var("CRABROUTER_REQUIRE_EBPF").as_deref() == Ok("1");

    let status = Command::new("clang")
        .args(["-O2", "-g", "-target", "bpf", &arch_inc, "-c"])
        .arg(&src)
        .arg("-o")
        .arg(&out_obj)
        .status();

    match status {
        Ok(s) if s.success() => {}
        Ok(s) => {
            panic!(
                "clang failed to compile {} with exit status {s}",
                src.display()
            );
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {
            assert!(
                !require_ebpf,
                "CRABROUTER_REQUIRE_EBPF=1 is set but clang was not found in PATH"
            );
            let _ = writeln!(
                stdout,
                "cargo:warning=clang not found; building without embedded eBPF bytecode"
            );
            let _ = fs::write(&out_obj, []);
        }
        Err(err) => {
            panic!("failed to invoke clang for {}: {err}", src.display());
        }
    }
}
