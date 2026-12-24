//! What only Windows needs: closing the app before its files are replaced, naming the program that
//! still holds one of them, and undoing a cut-short swap at the next login.

use std::ffi::{c_void, OsStr, OsString};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::ptr::null;
use std::time::{Duration, Instant};
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_MORE_DATA, ERROR_SUCCESS, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM,
    WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};
use windows_sys::Win32::System::RestartManager::{
    RmEndSession, RmGetList, RmRegisterResources, RmStartSession, CCH_RM_SESSION_KEY,
    RM_PROCESS_INFO,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, TerminateProcess,
    WaitForSingleObject, DETACHED_PROCESS, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    PROCESS_TERMINATE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, EnumWindows, GetClassNameW, GetWindowThreadProcessId, PostMessageW,
    WM_CLOSE,
};

const RUN_ONCE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce";
const RUN_ONCE_VALUE: &str = "inkling update recovery";
const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const LOGIN_VALUE: &str = "inkling companion";

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

fn text(buffer: &[u16]) -> String {
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

struct Running {
    pid: u32,
    handle: Handle,
    app: bool,
}

/// The processes whose program is inside `root`.
fn running(root: &Path, app: &str) -> Vec<Running> {
    let mut found = Vec::new();
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return found;
    }
    let snapshot = Handle(snapshot);
    let mut entry = unsafe { std::mem::zeroed::<PROCESSENTRY32W>() };
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    let root = lower(root);
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    while more != 0 {
        let pid = entry.th32ProcessID;
        if pid != unsafe { GetCurrentProcessId() } {
            if let Some((handle, path)) = open(pid) {
                if path.starts_with(&root) {
                    found.push(Running {
                        pid,
                        handle,
                        // The library service finishes by itself too, once the app or its
                        // tray icon has told it to.
                        app: path == root.join(app) || path.ends_with("inkling-library.exe"),
                    });
                }
            }
        }
        more = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
    found
}

fn lower(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_lowercase())
}

fn open(pid: u32) -> Option<(Handle, PathBuf)> {
    let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE;
    let handle = unsafe { OpenProcess(access, 0, pid) };
    if handle.is_null() {
        return None;
    }
    let handle = Handle(handle);
    let mut buffer = vec![0u16; 32 * 1024];
    let mut len = buffer.len() as u32;
    if unsafe { QueryFullProcessImageNameW(handle.0, 0, buffer.as_mut_ptr(), &mut len) } == 0 {
        return None;
    }
    let path = PathBuf::from(OsString::from_wide(&buffer[..len as usize]));
    Some((handle, lower(&path)))
}

fn exited(process: &Running, wait: Duration) -> bool {
    unsafe { WaitForSingleObject(process.handle.0, wait.as_millis() as u32) == WAIT_OBJECT_0 }
}

unsafe extern "system" fn close_window(window: HWND, pids: LPARAM) -> BOOL {
    let pids = &*(pids as *const Vec<u32>);
    let mut pid = 0;
    GetWindowThreadProcessId(window, &mut pid);
    let mut class = [0u16; 64];
    GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
    if pids.contains(&pid) && text(&class) == "Chrome_WidgetWin_1" {
        PostMessageW(window, WM_CLOSE, 0, 0);
    }
    1
}

/// Closes every program that runs from `root`. The app and the library service it may have left
/// running get up to `patience` to finish captures and close the library, the way they do when the
/// user quits. Returns how many had to be stopped.
pub fn close(root: &Path, app: &str, patience: Duration) -> usize {
    let until = Instant::now() + patience;
    let mut stopped = 0;
    // Programs that start others while they close are caught by the next pass.
    for _ in 0..3 {
        let processes = running(root, app);
        if processes.is_empty() {
            break;
        }
        let (apps, helpers): (Vec<_>, Vec<_>) =
            processes.into_iter().partition(|process| process.app);
        let pids: Vec<u32> = apps.iter().map(|process| process.pid).collect();
        unsafe { EnumWindows(Some(close_window), &pids as *const Vec<u32> as LPARAM) };
        for helper in &helpers {
            // The service has no window to close. It quits when its tray icon ends with 0, which
            // is how the user's own Quit there reaches it (apps/desktop/src/service/tray.ts).
            unsafe { TerminateProcess(helper.handle.0, 0) };
            exited(helper, Duration::from_secs(5));
        }
        for process in &apps {
            if !exited(process, until.saturating_duration_since(Instant::now())) {
                unsafe { TerminateProcess(process.handle.0, 1) };
                exited(process, Duration::from_secs(5));
                stopped += 1;
            }
        }
    }
    stopped
}

/// Starts `program` on its own, outside the install folder so that it holds no part of it.
pub fn start(program: &Path, args: &[&str]) -> io::Result<()> {
    let child = detached(Command::new(program).args(args))?;
    // Without this the reopened window stays behind the others.
    unsafe { AllowSetForegroundWindow(child.id()) };
    Ok(())
}

fn detached(command: &mut Command) -> io::Result<Child> {
    command
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(DETACHED_PROCESS)
        .spawn()
}

/// Starts inkling's background service again the way signing in does, when the user keeps one
/// (apps/desktop/src/login-entry.ts). An entry of another install is left alone.
pub fn start_in_background(root: &Path) -> io::Result<()> {
    let mut buffer = vec![0u16; 32 * 1024];
    let mut size = (buffer.len() * size_of::<u16>()) as u32;
    let found = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(RUN).as_ptr(),
            wide(LOGIN_VALUE).as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if found != ERROR_SUCCESS {
        return Ok(());
    }
    let command = text(&buffer);
    let Some((program, args)) = command
        .strip_prefix('"')
        .and_then(|rest| rest.split_once('"'))
    else {
        return Ok(());
    };
    let program = Path::new(program);
    if !lower(program).starts_with(lower(root)) {
        return Ok(());
    }
    detached(Command::new(program).raw_arg(args.trim_start())).map(drop)
}

/// The names of the programs that have `path` open, as Windows shows them.
pub fn holders(path: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let mut session = 0;
    let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
    unsafe {
        if RmStartSession(&mut session, 0, key.as_mut_ptr()) != ERROR_SUCCESS {
            return names;
        }
        let file = wide(path);
        if RmRegisterResources(session, 1, &file.as_ptr(), 0, null(), 0, null()) == ERROR_SUCCESS {
            let (mut needed, mut count, mut reason) = (0, 16, 0);
            let mut list = vec![std::mem::zeroed::<RM_PROCESS_INFO>(); count as usize];
            let result = RmGetList(
                session,
                &mut needed,
                &mut count,
                list.as_mut_ptr(),
                &mut reason,
            );
            if result == ERROR_SUCCESS || result == ERROR_MORE_DATA {
                names.extend(
                    list.iter()
                        .take(count as usize)
                        .map(|process| text(&process.strAppName)),
                );
            }
        }
        RmEndSession(session);
    }
    names.sort();
    names.dedup();
    names
}

/// Has the next login put the old version back, for a swap that never got to its end.
pub fn recover_at_login(program: &Path, root: &Path) -> io::Result<()> {
    let command = wide(format!(
        "\"{}\" recover --to \"{}\"",
        program.display(),
        root.display()
    ));
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            wide(RUN_ONCE).as_ptr(),
            wide(RUN_ONCE_VALUE).as_ptr(),
            REG_SZ,
            command.as_ptr() as *const c_void,
            (command.len() * 2) as u32,
        )
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
}

pub fn forget_recovery() {
    unsafe {
        RegDeleteKeyValueW(
            HKEY_CURRENT_USER,
            wide(RUN_ONCE).as_ptr(),
            wide(RUN_ONCE_VALUE).as_ptr(),
        )
    };
}
