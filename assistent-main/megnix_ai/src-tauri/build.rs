use std::fs;
use std::path::{Path, PathBuf};

fn copy_dir_all(src: impl AsRef<Path>, dst: impl AsRef<Path>) -> std::io::Result<()> {
    fs::create_dir_all(&dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        if ty.is_dir() {
            copy_dir_all(entry.path(), dst.as_ref().join(entry.file_name()))?;
        } else {
            fs::copy(entry.path(), dst.as_ref().join(entry.file_name()))?;
        }
    }
    Ok(())
}

fn get_cargo_target_dir() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let out_dir = std::env::var("OUT_DIR")?;
    let path = PathBuf::from(out_dir);
    let target_dir = path
        .ancestors()
        .nth(3)
        .ok_or("OUT_DIR is not deep enough")?;
    Ok(target_dir.to_path_buf())
}

fn main() {
    // Unconditionally use Visual Studio 17 2022 generator for CMake everywhere (dev & production)
    std::env::set_var("CMAKE_GENERATOR", "Visual Studio 17 2022");
    let mut windows = tauri_build::WindowsAttributes::new();

    // REVERTED: Application runs as a standard user (asInvoker).
    // NO STARTUP POPUPS. The app is now perceived as a standard 'Safe' application.
    let manifest = r#"
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v1">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false" />
      </requestedPrivileges>
    </security>
  </trustInfo>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*" />
    </dependentAssembly>
  </dependency>
</assembly>
"#;

    windows = windows.app_manifest(manifest);

    // Copy llama.cpp dynamic backends if they were compiled
    let backends_dir_opt = std::env::var("DEP_LLAMA_BACKENDS_DIR")
        .or_else(|_| std::env::var("DEP_LLAMA_CPP_SYS_2_BACKENDS_DIR"));

    if let Ok(backends_dir) = backends_dir_opt {
        let backends_path = Path::new(&backends_dir);
        if backends_path.exists() {
            println!(
                "cargo:warning=[BUILD] Found llama-cpp-sys-2 backends dir: {}",
                backends_dir
            );

            // 1. Copy to Cargo target profile directory (for local dev / cargo run)
            if let Ok(target_dir) = get_cargo_target_dir() {
                let dest_target_backends = target_dir.join("backends");
                println!(
                    "cargo:warning=[BUILD] Copying backends to target dir: {}",
                    dest_target_backends.display()
                );
                if let Err(e) = copy_dir_all(backends_path, &dest_target_backends) {
                    println!(
                        "cargo:warning=[BUILD] Failed to copy backends to target dir: {}",
                        e
                    );
                }
            }

            // 2. Copy to src-tauri/backends (for Tauri bundler resource packaging)
            let dest_tauri_backends = Path::new("backends");
            println!(
                "cargo:warning=[BUILD] Copying backends to tauri resources dir: {}",
                dest_tauri_backends.display()
            );
            if let Err(e) = copy_dir_all(backends_path, dest_tauri_backends) {
                println!(
                    "cargo:warning=[BUILD] Failed to copy backends to tauri resources dir: {}",
                    e
                );
            }
        }
    }

    // Copy core shared libraries (llama.dll, ggml.dll, ggml-base.dll) to the backends folder for packaging
    if let Ok(target_dir) = get_cargo_target_dir() {
        let dest_tauri_backends = Path::new("backends");
        let _ = fs::create_dir_all(dest_tauri_backends);
        for dll in &["llama.dll", "ggml.dll", "ggml-base.dll"] {
            let src = target_dir.join(dll);
            if src.exists() {
                let dest = dest_tauri_backends.join(dll);
                println!(
                    "cargo:warning=[BUILD] Copying core library {} to {}",
                    dll,
                    dest.display()
                );
                if let Err(e) = fs::copy(&src, &dest) {
                    println!(
                        "cargo:warning=[BUILD] Failed to copy core library {} to backends: {}",
                        dll, e
                    );
                }
            }
        }
    }

    // Ignore static CRT libraries when linking megnix_ai binary/library on MSVC
    // let target = std::env::var("TARGET").unwrap_or_default();
    // if target.contains("msvc") {
    //     println!("cargo:rustc-link-arg=/NODEFAULTLIB:libcpmt.lib");
    //     println!("cargo:rustc-link-arg=/NODEFAULTLIB:libcmt.lib");
    // }

    // Force Cargo to rerun the build script if any frontend asset under ../src changes
    fn track_frontend_dir(dir: &Path) {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    track_frontend_dir(&p);
                } else {
                    println!("cargo:rerun-if-changed={}", p.display());
                }
            }
        }
    }
    track_frontend_dir(Path::new("../src"));
    println!("cargo:rerun-if-changed=../src");

    // Auto-compile Windows native STT helper binary if needed
    #[cfg(windows)]
    {
        let stt_cs = Path::new("binaries/windows_stt.cs");
        let stt_exe = Path::new("binaries/windows_stt.exe");
        if stt_cs.exists() && !stt_exe.exists() {
            let csc = Path::new(r"C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe");
            let ref_dll = Path::new(r"C:\Windows\Microsoft.NET\Framework64\v4.0.30319\WPF\System.Speech.dll");
            if csc.exists() && ref_dll.exists() {
                let _ = std::process::Command::new(csc)
                    .args(&[
                        "/target:exe",
                        "/out:binaries/windows_stt.exe",
                        &format!("/reference:{}", ref_dll.display()),
                        "binaries/windows_stt.cs",
                    ])
                    .output();
            }
        }
    }

    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
        .expect("failed to run build script");
}
