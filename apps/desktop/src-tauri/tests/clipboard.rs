#[cfg(test)]
mod tests {
    use flow_video::{clipboard::start, service::Service};
    use serde_json::json;
    use std::time::Duration;
    use windows_sys::Win32::System::{DataExchange::*, Memory::*};
    unsafe fn copy(text: &str) {
        let units: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        for _ in 0..20 {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                EmptyClipboard();
                let h = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2);
                let p = GlobalLock(h) as *mut u16;
                std::ptr::copy_nonoverlapping(units.as_ptr(), p, units.len());
                GlobalUnlock(h);
                assert!(!SetClipboardData(13, h).is_null());
                CloseClipboard();
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("clipboard busy")
    }
    #[test]
    #[ignore = "uses real Windows clipboard; writes only public test URLs"]
    fn windows_events_ignore_old_text_and_dedupe_new() {
        let d = tempfile::tempdir().unwrap();
        let s = Service::new(d.path().into(), d.path().into(), None).unwrap();
        s.save_settings(
            json!({"downloadDir":d.path(),"preset":"sourceBest","autoCaptureEnabled":true}),
        )
        .unwrap();
        s.running.store(2, std::sync::atomic::Ordering::SeqCst);
        unsafe { copy("https://example.com/old") };
        start(&s);
        std::thread::sleep(Duration::from_millis(500));
        assert!(s.jobs().unwrap().is_empty());
        for _ in 0..10 {
            unsafe { copy("https://example.com/new") };
            std::thread::sleep(Duration::from_millis(80));
        }
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(s.jobs().unwrap().len(), 1);
        unsafe { copy("普通文字，不是网址") };
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(s.jobs().unwrap().len(), 1);
        s.save_settings(
            json!({"downloadDir":d.path(),"preset":"sourceBest","autoCaptureEnabled":false}),
        )
        .unwrap();
        unsafe { copy("https://example.com/disabled") };
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(s.jobs().unwrap().len(), 1);
        s.shutdown();
        std::thread::sleep(Duration::from_millis(200));
    }
}
