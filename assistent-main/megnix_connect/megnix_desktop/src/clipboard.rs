use anyhow::{anyhow, Result};
#[cfg(not(target_os = "windows"))]
use std::sync::{Mutex, OnceLock};

#[cfg(not(target_os = "windows"))]
fn mock_clipboard() -> &'static Mutex<String> {
    static CLIPBOARD: OnceLock<Mutex<String>> = OnceLock::new();
    CLIPBOARD.get_or_init(|| Mutex::new(String::new()))
}

#[cfg(target_os = "windows")]
pub fn get_clipboard_text() -> Result<String> {
    use windows::Win32::System::DataExchange::{OpenClipboard, CloseClipboard, GetClipboardData};
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    use windows::Win32::Foundation::{HWND, HGLOBAL};

    unsafe {
        OpenClipboard(HWND::default()).map_err(|e| anyhow!("Failed to open Windows clipboard: {:?}", e))?;

        let handle_res = GetClipboardData(13); // 13 is CF_UNICODETEXT
        if handle_res.is_err() {
            let _ = CloseClipboard();
            return Ok(String::new());
        }
        let handle = handle_res.unwrap();
        if handle.is_invalid() {
            let _ = CloseClipboard();
            return Ok(String::new());
        }

        let h_global = HGLOBAL(handle.0 as *mut std::ffi::c_void);
        let ptr = GlobalLock(h_global);
        if ptr.is_null() {
            let _ = CloseClipboard();
            return Err(anyhow!("Failed to lock clipboard global memory"));
        }

        // Parse wide character string (UTF-16) null-terminated
        let mut len = 0;
        let wide_ptr = ptr as *const u16;
        while *wide_ptr.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(wide_ptr, len);
        let text = String::from_utf16_lossy(slice);

        let _ = GlobalUnlock(h_global);
        let _ = CloseClipboard();

        Ok(text)
    }
}

#[cfg(target_os = "windows")]
pub fn set_clipboard_text(text: &str) -> Result<()> {
    use windows::Win32::System::DataExchange::{OpenClipboard, CloseClipboard, SetClipboardData, EmptyClipboard};
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::Foundation::{HWND, HANDLE};

    unsafe {
        OpenClipboard(HWND::default()).map_err(|e| anyhow!("Failed to open Windows clipboard: {:?}", e))?;

        if let Err(e) = EmptyClipboard() {
            let _ = CloseClipboard();
            return Err(anyhow!("Failed to empty Windows clipboard: {:?}", e));
        }

        if text.is_empty() {
            let _ = CloseClipboard();
            return Ok(());
        }

        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let size_in_bytes = wide.len() * 2;

        let h_mem = GlobalAlloc(GMEM_MOVEABLE, size_in_bytes).map_err(|e| anyhow!("Failed to allocate global memory: {:?}", e))?;
        if h_mem.0.is_null() {
            let _ = CloseClipboard();
            return Err(anyhow!("Allocated HGLOBAL handle is null"));
        }

        let ptr = GlobalLock(h_mem);
        if ptr.is_null() {
            let _ = CloseClipboard();
            return Err(anyhow!("Failed to lock allocated global memory"));
        }

        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr as *mut u16, wide.len());

        let _ = GlobalUnlock(h_mem);

        if SetClipboardData(13, HANDLE(h_mem.0 as isize)).is_err() {
            let _ = CloseClipboard();
            return Err(anyhow!("Failed to set Windows clipboard data"));
        }

        let _ = CloseClipboard();
        Ok(())
    }
}

#[cfg(not(target_os = "windows"))]
pub fn get_clipboard_text() -> Result<String> {
    let mock = mock_clipboard().lock().unwrap();
    Ok(mock.clone())
}

#[cfg(not(target_os = "windows"))]
pub fn set_clipboard_text(text: &str) -> Result<()> {
    let mut mock = mock_clipboard().lock().unwrap();
    *mock = text.to_string();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clipboard_roundtrip() -> Result<()> {
        let test_str = "Hello megnix Clipboard Sync Engine!";
        set_clipboard_text(test_str)?;
        let retrieved = get_clipboard_text()?;
        assert_eq!(retrieved, test_str);
        Ok(())
    }
}
