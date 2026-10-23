use crate::service::Service;
use std::sync::{Arc, OnceLock, Weak};
use windows_sys::Win32::{
    Foundation::*,
    System::{DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*},
    UI::WindowsAndMessaging::*,
};
static SERVICE: OnceLock<Weak<Service>> = OnceLock::new();
static SEQUENCE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_CLIPBOARDUPDATE {
        let seq = GetClipboardSequenceNumber();
        if SEQUENCE.swap(seq, std::sync::atomic::Ordering::SeqCst) != seq {
            if let Some(s) = SERVICE.get().and_then(Weak::upgrade) {
                if s.settings()["autoCaptureEnabled"] == true && OpenClipboard(hwnd) != 0 {
                    let handle = GetClipboardData(13);
                    if !handle.is_null() {
                        let size = GlobalSize(handle);
                        if size > 0 && size <= 32768 {
                            let ptr = GlobalLock(handle) as *const u16;
                            if !ptr.is_null() {
                                let slice = std::slice::from_raw_parts(ptr, size / 2);
                                let end = slice.iter().position(|n| *n == 0).unwrap_or(slice.len());
                                let text = String::from_utf16_lossy(&slice[..end]);
                                GlobalUnlock(handle);
                                if let Ok(url) = crate::quality::input(&text) {
                                    let preset = s.settings()["preset"]
                                        .as_str()
                                        .unwrap_or("sourceBest")
                                        .to_string();
                                    let _ = s.submit(&url, &preset, false);
                                }
                            }
                        }
                    }
                    CloseClipboard();
                }
            }
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, w, l)
}
pub fn start(service: &Arc<Service>) {
    let _ = SERVICE.set(Arc::downgrade(service));
    std::thread::spawn(|| unsafe {
        let class: Vec<u16> = "FlowVideoClipboard\0".encode_utf16().collect();
        let instance = GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        if RegisterClassW(&wc) == 0 {
            return;
        }
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        SEQUENCE.store(
            GetClipboardSequenceNumber(),
            std::sync::atomic::Ordering::SeqCst,
        );
        if AddClipboardFormatListener(hwnd) == 0 {
            return;
        }
        let mut msg = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        RemoveClipboardFormatListener(hwnd);
        DestroyWindow(hwnd);
    });
}
