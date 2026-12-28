use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn compile(command: &mut Command, tool: &str) {
    let result = command.output().unwrap_or_else(|error| {
        panic!("Cannot start {tool} to compile z7ii-pixelshift: {error}");
    });
    assert!(
        result.status.success(),
        "{tool} could not compile z7ii-pixelshift:\n{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

fn sources(directory: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = fs::read_dir(directory)
        .expect("read pixel-shift source directory")
        .map(|entry| entry.expect("read pixel-shift source entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "c") && !path.ends_with("main.c"))
        .collect();
    files.sort();
    files
}

pub fn build() {
    println!("cargo:rerun-if-changed=vendor/pixelshift");
    let target_os = env::var("CARGO_CFG_TARGET_OS").expect("Cargo target OS");
    let windows = target_os == "windows";
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    let source = Path::new("vendor/pixelshift");
    let executable = out_dir.join(if windows {
        "z7ii-pixelshift.exe"
    } else {
        "z7ii-pixelshift"
    });
    let compiler = if windows { "gcc" } else { "cc" };
    let mut command = Command::new(compiler);
    if target_os == "macos" {
        let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
            Ok("aarch64") => "arm64",
            Ok("x86_64") => "x86_64",
            _ => panic!("Unsupported macOS target architecture"),
        };
        println!("cargo:rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");
        command.args(["-arch", arch]);
    }
    command
        .args([
            "-std=gnu11",
            "-O3",
            "-DNDEBUG",
            "-ffreestanding",
            "-fno-builtin",
        ])
        .arg("-I")
        .arg(source.join("core"))
        .arg(source.join("desktop.c"))
        .args(sources(&source.join("src")))
        .args(sources(&source.join("core")))
        .args(["-pthread", "-lm"]);
    if windows {
        let resource = out_dir.join("pixelshift-manifest.o");
        compile(
            Command::new("windres")
                .current_dir(source)
                .args(["-i", "desktop.rc", "-O", "coff", "-o"])
                .arg(&resource),
            "windres",
        );
        command.arg(resource).args(["-static", "-lpsapi"]);
    }
    compile(command.arg("-o").arg(&executable), compiler);
    println!(
        "cargo:rustc-env=ZTOOLS_PIXELSHIFT_HELPER={}",
        executable.display()
    );
}
