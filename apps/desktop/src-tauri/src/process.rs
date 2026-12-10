//! A suspended child is assigned to a kill-on-close Windows Job before it runs.
use std::{
    io::{BufRead, BufReader},
    os::windows::{io::AsRawHandle, process::CommandExt},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use windows_sys::Win32::{Foundation::CloseHandle, System::JobObjects::*};
#[link(name = "ntdll")]
extern "system" {
    fn NtResumeProcess(process: *mut std::ffi::c_void) -> i32;
}
struct Tree(*mut std::ffi::c_void);
impl Drop for Tree {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
pub fn run(
    exe: &std::path::Path,
    args: &[String],
    cancel: Arc<AtomicBool>,
    timeout: Duration,
    line: impl FnMut(&str),
) -> Result<String, String> {
    run_observed(exe,args,cancel,timeout,line,|_|{})
}
pub fn run_observed(
    exe: &std::path::Path,
    args: &[String],
    cancel: Arc<AtomicBool>,
    timeout: Duration,
    line: impl FnMut(&str),
    mut observe: impl FnMut(crate::diagnostics::ProcessEvent),
) -> Result<String,String> {
    use crate::diagnostics::{classify,ProcessEvent};
    let start=Instant::now();
    let mut exit_code=None;
    let mut last_cause=None;
    observe(ProcessEvent::Started);
    let result=run_inner(exe,args,cancel,timeout,line,|event| {
        if let ProcessEvent::Diagnostic{ref cause,warning:false}=event {
            if cause.code!="unclassified" {last_cause=Some(cause.clone());}
        }
        observe(event);
    },&mut exit_code);
    let cause=result.as_ref().err().map(|e| {
        if exit_code.is_none(){classify(e)}else{last_cause.unwrap_or_else(||classify(""))}
    });
    observe(ProcessEvent::Finished{exit_code,elapsed_ms:start.elapsed().as_millis() as u64,cause});
    result
}
fn run_inner(
    exe: &std::path::Path,
    args: &[String],
    cancel: Arc<AtomicBool>,
    timeout: Duration,
    mut line: impl FnMut(&str),
    mut observe: impl FnMut(crate::diagnostics::ProcessEvent),
    exit_code: &mut Option<i32>,
) -> Result<String, String> {
    let mut command = Command::new(exe);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(0x08000000 | 0x00000004);
    let mut child = command.spawn().map_err(|e| format!("无法启动依赖：{e}"))?;
    let tree = unsafe {
        let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if h.is_null() {
            let _ = child.kill();
            return Err("无法建立进程树保护".into());
        }
        let tree = Tree(h);
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            h,
            JobObjectExtendedLimitInformation,
            &info as *const _ as _,
            std::mem::size_of_val(&info) as u32,
        ) == 0
            || AssignProcessToJobObject(h, child.as_raw_handle()) == 0
        {
            let _ = child.kill();
            return Err("无法隔离下载进程树".into());
        }
        if NtResumeProcess(child.as_raw_handle()) < 0 {
            let _ = child.kill();
            return Err("无法恢复下载进程".into());
        }
        tree
    };
    let (tx, rx) = mpsc::channel();
    let out = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    let tx2 = tx.clone();
    let reader = std::thread::spawn(move || read_pipe(out, false, tx));
    let errors = std::thread::spawn(move || read_pipe(err, true, tx2));
    let start = Instant::now();
    let mut stdout = String::new();
    let mut stderr = String::new();
    let result = loop {
        while let Ok((error, s)) = rx.try_recv() {
            if error {
                observe(crate::diagnostics::ProcessEvent::Diagnostic{cause:crate::diagnostics::classify(&s),warning:s.starts_with("WARNING:")});
                if stderr.len() < 16000 {
                    stderr.push_str(&redact(&s));
                    stderr.push('\n')
                }
            } else {
                line(&s);
                if stdout.len() < 32 * 1024 * 1024 {
                    stdout.push_str(&s);
                    stdout.push('\n')
                }
            }
        }
        if cancel.load(Ordering::SeqCst) {
            break Err("任务已取消".into());
        }
        if start.elapsed() > timeout {
            break Err("操作超时，请检查网络后重试".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {}
            Err(e) => break Err(e.to_string()),
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    drop(tree);
    let _ = child.wait();
    let _ = reader.join();
    let _ = errors.join();
    for (error, s) in rx.try_iter() {
        if error {
            observe(crate::diagnostics::ProcessEvent::Diagnostic{cause:crate::diagnostics::classify(&s),warning:s.starts_with("WARNING:")});
            if stderr.len() < 16000 {
                stderr.push_str(&redact(&s));
                stderr.push('\n')
            }
        } else {
            line(&s);
            if stdout.len() < 32 * 1024 * 1024 {
                stdout.push_str(&s);
                stdout.push('\n')
            }
        }
    }
    let status = result?;
    *exit_code=status.code();
    if !status.success() {
        return Err(if stderr.trim().is_empty() {
            format!("引擎退出：{status}")
        } else {
            stderr
        });
    }
    Ok(stdout)
}
fn read_pipe(pipe: impl std::io::Read, error: bool, tx: mpsc::Sender<(bool, String)>) {
    // Windows tools may mix encodings. Invalid UTF-8 must not close the pipe
    // and discard all later structured progress or failure diagnostics.
    for bytes in BufReader::new(pipe).split(b'\n') {
        let bytes = match bytes {
            Ok(v) => v,
            Err(_) => {
                let _ = tx.send((true, "无法读取引擎输出管道".into()));
                break;
            }
        };
        let text = String::from_utf8_lossy(&bytes).trim_end_matches('\r').to_owned();
        if tx.send((error, text)).is_err() { break; }
    }
}
pub fn redact(s: &str) -> String {
    s.lines()
        .map(|line| {
            let lower = line.to_lowercase();
            if ["cookie", "authorization", "bearer ", "password", "token="]
                .iter()
                .any(|p| lower.contains(p))
            {
                return "[包含认证信息的引擎诊断已隐藏]".into();
            }
            line.split_whitespace()
                .map(|word| {
                    if word.contains("://") {
                        "[URL 已隐藏]"
                    } else {
                        word
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<String>>()
        .join("\n")
}
