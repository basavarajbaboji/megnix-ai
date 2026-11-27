// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn setup_panic_hook() {
    std::panic::set_hook(Box::new(|panic_info| {
        let timestamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let payload = if let Some(s) = panic_info.payload().downcast_ref::<&str>() {
            s.to_string()
        } else if let Some(s) = panic_info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "Unknown panic payload".to_string()
        };

        let location = if let Some(loc) = panic_info.location() {
            format!("{}:{}:{}", loc.file(), loc.line(), loc.column())
        } else {
            "unknown location".to_string()
        };

        let crash_msg = format!(
            "[{}] Megnix AI encountered an unexpected fatal error:\nPayload: {}\nLocation: {}\n",
            timestamp, payload, location
        );

        let mut log_dest = String::new();
        if let Some(mut log_dir) = dirs_next::data_local_dir() {
            log_dir.push("com.megnix.ai");
            let _ = std::fs::create_dir_all(&log_dir);
            let log_file = log_dir.join("crash.log");
            log_dest = log_file.to_string_lossy().to_string();

            // Auto-rotate if crash.log exceeds 2MB
            const MAX_CRASH_LOG_BYTES: u64 = 2 * 1024 * 1024;
            if let Ok(meta) = std::fs::metadata(&log_file) {
                if meta.len() > MAX_CRASH_LOG_BYTES {
                    let backup_file = log_dir.join("crash.1.log");
                    let _ = std::fs::rename(&log_file, backup_file);
                }
            }

            use std::io::Write;
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&log_file)
            {
                let _ = writeln!(file, "{}", crash_msg);
            }
        }

        eprintln!("{}", crash_msg);

        #[cfg(target_os = "windows")]
        {
            use windows::core::PCWSTR;
            use windows::Win32::UI::WindowsAndMessaging::*;

            let dialog_text = if !log_dest.is_empty() {
                format!(
                    "Megnix AI crashed unexpectedly:\n\n{}\n\nLocation:\n{}\n\nA crash log was saved to:\n{}",
                    payload, location, log_dest
                )
            } else {
                format!(
                    "Megnix AI crashed unexpectedly:\n\n{}\n\nLocation:\n{}",
                    payload, location
                )
            };

            let title_wide: Vec<u16> = "Megnix AI - Unexpected Error"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let message_wide: Vec<u16> = dialog_text
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();

            unsafe {
                let _ = MessageBoxW(
                    None,
                    PCWSTR::from_raw(message_wide.as_ptr()),
                    PCWSTR::from_raw(title_wide.as_ptr()),
                    MB_OK | MB_ICONERROR | MB_SYSTEMMODAL | MB_SETFOREGROUND | MB_TOPMOST,
                );
            }
        }
    }));
}

fn main() {
    setup_panic_hook();

    #[cfg(target_os = "windows")]
    {
        // High-performance WebView2 hardware & rendering flags:
        // - Prevent discarding GPU tiles or sleeping the compositor thread when window is occluded/unfocused
        // - Keep renderer process at normal priority so refocusing is instantaneous
        // - Enable zero-copy GPU memory buffers and multi-threaded tile rasterization
        let browser_args = [
            "--disable-backgrounding-occluded-windows",
            "--disable-renderer-backgrounding",
            "--disable-background-timer-throttling",
            "--enable-gpu-rasterization",
            "--enable-zero-copy",
            "--ignore-gpu-blocklist",
            "--num-raster-threads=4",
        ].join(" ");

        let current = std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").unwrap_or_default();
        if !current.contains("--disable-backgrounding-occluded-windows") {
            let combined = if current.trim().is_empty() {
                browser_args
            } else {
                format!("{} {}", current.trim(), browser_args)
            };
            std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", combined);
        }
    }

    // Force rebuild trigger to pack latest frontend assets
    megnix_ai_lib::run()
}
// Trigger rebuild: 2026-09-17T03:02:00
