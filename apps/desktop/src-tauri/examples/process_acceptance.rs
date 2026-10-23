use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--child") {
        std::thread::sleep(Duration::from_secs(60));
        return;
    }
    if args.get(1).map(String::as_str) == Some("--parent") {
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--child")
            .spawn()
            .unwrap();
        std::fs::write(&args[2], child.id().to_string()).unwrap();
        std::thread::sleep(Duration::from_secs(60));
        return;
    }
    let pidfile = std::env::temp_dir().join(format!("flow-tree-{}.pid", uuid::Uuid::new_v4()));
    let cancel = Arc::new(AtomicBool::new(false));
    let c = cancel.clone();
    let p = pidfile.clone();
    let killer = std::thread::spawn(move || {
        for _ in 0..100 {
            if p.exists() {
                std::thread::sleep(Duration::from_millis(250));
                c.store(true, Ordering::SeqCst);
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("child never started")
    });
    let result = flow_video::process::run(
        &std::env::current_exe().unwrap(),
        &["--parent".into(), pidfile.to_string_lossy().into()],
        cancel,
        Duration::from_secs(15),
        |_| {},
    );
    killer.join().unwrap();
    assert!(result.is_err());
    let pid: u32 = std::fs::read_to_string(&pidfile).unwrap().parse().unwrap();
    unsafe {
        use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::*};
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !h.is_null() {
            assert_eq!(WaitForSingleObject(h, 3000), 0);
            CloseHandle(h);
        }
    }
    std::fs::remove_file(pidfile).unwrap();
    println!("CANCEL_TERMINATED_PARENT_AND_CHILD_OK");
}
