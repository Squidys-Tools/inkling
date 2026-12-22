#![windows_subsystem = "windows"]

use std::env;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{exit, Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

use tao::dpi::{LogicalSize, PhysicalPosition};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::run_return::EventLoopExtRunReturn;
use tao::platform::windows::{IconExtWindows, WindowExtWindows};
use tao::window::{Icon, Window, WindowBuilder};
use windows_sys::Win32::Foundation::{HANDLE, HWND, SYSTEMTIME};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows_sys::Win32::System::SystemInformation::GetSystemTime;
use windows_sys::Win32::System::Threading::{
    GetProcessIoCounters, WaitForSingleObject, IO_COUNTERS,
};
use wry::{WebContext, WebViewBuilder};

// pack.ts appends `[html][nsis][u64 htmlLen][u64 nsisLen][u64 installedBytes][magic]`.
const MAGIC: &[u8; 8] = b"INKSETUP";
const TRAILER_LEN: u64 = 32;
const DETACHED_PROCESS: u32 = 0x0000_0008;
const WAIT_TIMEOUT: u32 = 0x102;
const POLL_MS: u32 = 150;
// Set by the verify-inkling harness: samples go to <dir>/progress.log and "open"
// never starts the installed app, which would open the real library.
const DEV_ENV: &str = "INKLING_SETUP_DEV";
// build/installer.nsh exits with this when NSIS registered the install but wrote no files.
const NSIS_NO_FILES: i32 = 3;

enum UserEvent {
    Ipc(String),
    Progress(f64),
    Done,
    Failed(String),
}

struct Payload {
    html: String,
    nsis_offset: u64,
    nsis_len: u64,
    installed_bytes: u64,
}

#[derive(Clone)]
struct InstallJob {
    exe: PathBuf,
    nsis_offset: u64,
    nsis_len: u64,
    installed_bytes: u64,
    args: Arc<Vec<OsString>>,
    proxy: EventLoopProxy<UserEvent>,
    installing: Arc<AtomicBool>,
}

fn main() {
    exit(real_main());
}

fn real_main() -> i32 {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    let exe = match env::current_exe() {
        Ok(exe) => exe,
        Err(_) => return 1,
    };
    let payload = match read_payload(&exe) {
        Ok(payload) => payload,
        Err(error) => {
            log(&format!("setup could not read itself  {}", reason(&error)));
            return 1;
        }
    };
    let silent = args
        .iter()
        .any(|arg| arg.to_string_lossy().eq_ignore_ascii_case("/S"));
    log(if silent {
        "setup started without a window"
    } else {
        "setup started"
    });
    if silent {
        return run_nsis(&exe, &payload, &args);
    }
    match gui(&exe, &payload, &args) {
        Ok(code) => code,
        // No WebView2 runtime or a dead window: hand off to the NSIS UI.
        Err(_) => {
            log("setup's own window could not open, so the plain installer runs");
            run_nsis(&exe, &payload, &args)
        }
    }
}

fn read_payload(exe: &Path) -> io::Result<Payload> {
    let mut file = File::open(exe)?;
    let file_len = file.metadata()?.len();
    if file_len < TRAILER_LEN {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "stub too small"));
    }
    file.seek(SeekFrom::End(-(TRAILER_LEN as i64)))?;
    let mut trailer = [0u8; TRAILER_LEN as usize];
    file.read_exact(&mut trailer)?;
    if trailer[24..32] != *MAGIC {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "bad magic"));
    }
    let html_len = u64::from_le_bytes(trailer[0..8].try_into().unwrap());
    let nsis_len = u64::from_le_bytes(trailer[8..16].try_into().unwrap());
    let installed_bytes = u64::from_le_bytes(trailer[16..24].try_into().unwrap());
    let nsis_offset = file_len
        .checked_sub(TRAILER_LEN)
        .and_then(|end| end.checked_sub(nsis_len))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "bad nsis length"))?;
    let html_offset = nsis_offset
        .checked_sub(html_len)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "bad html length"))?;
    file.seek(SeekFrom::Start(html_offset))?;
    let mut html_bytes = vec![0u8; html_len as usize];
    file.read_exact(&mut html_bytes)?;
    let html = String::from_utf8(html_bytes)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "html is not utf-8"))?;
    Ok(Payload {
        html,
        nsis_offset,
        nsis_len,
        installed_bytes,
    })
}

fn temp_dir() -> PathBuf {
    env::temp_dir().join(format!("inkling-setup-{}", std::process::id()))
}

fn extract_nsis(exe: &Path, nsis_offset: u64, nsis_len: u64) -> io::Result<PathBuf> {
    let dir = temp_dir();
    fs::create_dir_all(&dir)?;
    let nsis_path = dir.join("inkling-installer.exe");
    let mut src = File::open(exe)?;
    src.seek(SeekFrom::Start(nsis_offset))?;
    let mut dst = File::create(&nsis_path)?;
    io::copy(&mut src.take(nsis_len), &mut dst)?;
    Ok(nsis_path)
}

// Headless `/S` and the no-WebView2 fallback share this: run the carried NSIS
// with the caller's own args and return its exit code.
fn run_nsis(exe: &Path, payload: &Payload, args: &[OsString]) -> i32 {
    let code = (|| -> io::Result<i32> {
        let nsis = extract_nsis(exe, payload.nsis_offset, payload.nsis_len)?;
        let status = Command::new(nsis)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?;
        Ok(status.code().unwrap_or(1))
    })();
    let _ = fs::remove_dir_all(temp_dir());
    match code {
        Ok(code) => {
            log(&format!("the installer finished  code={code}"));
            code
        }
        Err(error) => {
            log(&format!("the installer could not run  {}", reason(&error)));
            1
        }
    }
}

fn gui(exe: &Path, payload: &Payload, args: &[OsString]) -> Result<i32, String> {
    let mut builder = EventLoopBuilder::<UserEvent>::with_user_event();
    let event_loop = builder.build();
    let icon = Icon::from_resource(1, None).ok();
    let window = Arc::new(
        WindowBuilder::new()
            .with_title("inkling Setup")
            .with_inner_size(LogicalSize::new(480.0, 320.0))
            .with_resizable(false)
            .with_minimizable(true)
            .with_maximizable(false)
            .with_closable(true)
            .with_decorations(false)
            .with_visible(true)
            .with_window_icon(icon)
            .build(&event_loop)
            .map_err(|e| e.to_string())?,
    );
    window.set_undecorated_shadow(true);
    center_window(&window);
    round_corners(window.hwnd() as HWND);

    let proxy_ipc = event_loop.create_proxy();
    let proxy_events = event_loop.create_proxy();
    let mut web_context = WebContext::new(Some(env::temp_dir().join("inkling-setup-webview")));
    let webview = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_html(payload.html.clone())
        .with_background_color((12, 12, 11, 255))
        .with_devtools(cfg!(debug_assertions))
        .with_ipc_handler(move |request| {
            let _ = proxy_ipc.send_event(UserEvent::Ipc(request.into_body()));
        })
        .build(&*window)
        .map_err(|e| e.to_string())?;

    let installing = Arc::new(AtomicBool::new(false));
    let job = InstallJob {
        exe: exe.to_path_buf(),
        nsis_offset: payload.nsis_offset,
        nsis_len: payload.nsis_len,
        installed_bytes: payload.installed_bytes,
        args: Arc::new(args.to_vec()),
        proxy: proxy_events.clone(),
        installing: installing.clone(),
    };
    let app_exe = app_exe(args);
    let mut event_loop = event_loop;
    let code = event_loop.run_return(move |event, _target, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(UserEvent::Ipc(message)) => match message.as_str() {
                "ready" => {
                    window.set_visible(true);
                    window.set_focus();
                }
                "drag" => {
                    let _ = window.drag_window();
                }
                "minimize" => window.set_minimized(true),
                "install" => {
                    if !installing.swap(true, Ordering::SeqCst) {
                        let job = job.clone();
                        thread::spawn(move || run_install(job));
                    }
                }
                "open" => {
                    if let Some(dir) = env::var_os(DEV_ENV) {
                        dev_log(Path::new(&dir), "open");
                    } else if let Some(exe) = &app_exe {
                        spawn_app(exe);
                    }
                    *control_flow = ControlFlow::Exit;
                }
                "close" | "quit" => {
                    if !installing.load(Ordering::SeqCst) {
                        *control_flow = ControlFlow::Exit;
                    }
                }
                _ => {}
            },
            Event::UserEvent(UserEvent::Progress(fraction)) => {
                let _ = webview.evaluate_script(&format!("setup.progress({fraction})"));
            }
            Event::UserEvent(UserEvent::Done) => {
                let _ = webview.evaluate_script("setup.done()");
            }
            Event::UserEvent(UserEvent::Failed(detail)) => {
                let _ = webview.evaluate_script(&format!("setup.failed({})", js_string(&detail)));
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if !installing.load(Ordering::SeqCst) {
                    *control_flow = ControlFlow::Exit;
                }
            }
            _ => {}
        }
    });
    let _ = fs::remove_dir_all(temp_dir());
    Ok(code)
}

fn center_window(window: &Window) {
    let Some(monitor) = window
        .current_monitor()
        .or_else(|| window.primary_monitor())
    else {
        return;
    };
    let size = window.inner_size();
    let monitor_size = monitor.size();
    let monitor_pos = monitor.position();
    window.set_outer_position(PhysicalPosition::new(
        monitor_pos.x + (monitor_size.width as i32 - size.width as i32) / 2,
        monitor_pos.y + (monitor_size.height as i32 - size.height as i32) / 2,
    ));
}

fn round_corners(hwnd: HWND) {
    unsafe {
        let preference = DWMWCP_ROUND;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &preference as *const _ as *const std::ffi::c_void,
            std::mem::size_of_val(&preference) as u32,
        );
    }
}

fn run_install(job: InstallJob) {
    let outcome = install_inner(&job);
    let _ = fs::remove_dir_all(temp_dir());
    job.installing.store(false, Ordering::SeqCst);
    // NSIS exits 0 when it could not write the app, so success also needs it on disk.
    let installed = app_exe(&job.args).is_some_and(|exe| exe.is_file());
    match &outcome {
        Ok(code) => log(&format!(
            "the installer finished  code={code}  installed={installed}"
        )),
        Err(_) => log("the installer did not finish"),
    }
    let not_installed = || {
        let dir = install_dir(&job.args).unwrap_or_default();
        UserEvent::Failed(format!(
            "Setup couldn't write inkling's files to {}",
            dir.display()
        ))
    };
    let _ = job.proxy.send_event(match outcome {
        Ok(0) if installed => UserEvent::Done,
        Ok(0 | NSIS_NO_FILES) => not_installed(),
        Ok(code) => UserEvent::Failed(format!("Setup exited with code {code}")),
        Err(detail) => UserEvent::Failed(detail),
    });
}

fn install_inner(job: &InstallJob) -> Result<i32, String> {
    let nsis = extract_nsis(&job.exe, job.nsis_offset, job.nsis_len).map_err(|e| {
        log(&format!(
            "the installer could not be unpacked  {}",
            reason(&e)
        ));
        format!("Could not unpack the installer: {e}")
    })?;
    let scratch = temp_dir().join("t");
    let _ = fs::create_dir_all(&scratch);
    let mut child = Command::new(nsis)
        .env("TEMP", &scratch)
        .env("TMP", &scratch)
        .arg("/S")
        .args(job.args.iter())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            log(&format!("the installer could not start  {}", reason(&e)));
            format!("Could not start setup: {e}")
        })?;
    watch_install(&mut child, job, &job.proxy);
    let code = child.wait().map_err(|e| e.to_string())?.code().unwrap_or(1);
    Ok(code)
}

// NSIS's write count varied 1x to 2x between identical installs, so the bar follows
// its phases, each with an exact target: reading the payload (nsis_len), a running-app
// check with no byte signal (eased on time), staging into its TEMP, which the stub
// points at its own folder (nsis_len + installed_bytes), then copying into the install
// folder (installed_bytes). Shares match the phases' measured durations.
const READ_SHARE: f64 = 0.10;
const CHECK_SHARE: f64 = 0.25;
const STAGE_SHARE: f64 = 0.40;
const CHECK_EASE_SECS: f64 = 2.5;

fn watch_install(child: &mut Child, job: &InstallJob, proxy: &EventLoopProxy<UserEvent>) {
    // The Child's own handle carries SYNCHRONIZE; a query-only OpenProcess handle
    // makes WaitForSingleObject fail at once and the bar never moves.
    let handle = child.as_raw_handle() as HANDLE;
    let dir = install_dir(&job.args);
    let dev = env::var_os(DEV_ENV).map(PathBuf::from);
    if let Some(log) = &dev {
        dev_log(
            log,
            &format!(
                "start nsis={} installed={}",
                job.nsis_len, job.installed_bytes
            ),
        );
    }
    let started = std::time::Instant::now();
    // A reinstall first uninstalls the old copy, so only growth past the folder's
    // smallest size counts.
    let mut floor = u64::MAX;
    let mut staged_max = 0u64;
    let mut read_done: Option<std::time::Instant> = None;
    let mut last = 0f64;
    loop {
        let wait = unsafe { WaitForSingleObject(handle, POLL_MS) };
        let mut counters = unsafe { std::mem::zeroed::<IO_COUNTERS>() };
        let reads = if unsafe { GetProcessIoCounters(handle, &mut counters) } != 0 {
            counters.ReadTransferCount
        } else {
            0
        };
        let landed = dir.as_deref().map_or(0, dir_bytes);
        let staged = dir_bytes(&temp_dir().join("t"));
        floor = floor.min(landed);
        staged_max = staged_max.max(staged);
        let read = (reads as f64 / job.nsis_len.max(1) as f64).min(1.0);
        if read >= 1.0 && read_done.is_none() {
            read_done = Some(std::time::Instant::now());
        }
        let stage_target = (job.nsis_len + job.installed_bytes).max(1) as f64;
        let stage = (staged_max as f64 / stage_target).min(1.0);
        // NSIS puts its plugin DLLs in TEMP first; staging starts with the payload.
        let check = if stage > 0.01 {
            1.0
        } else {
            read_done.map_or(0.0, |at| {
                1.0 - (-at.elapsed().as_secs_f64() / CHECK_EASE_SECS).exp()
            })
        };
        let copy = ((landed - floor) as f64 / job.installed_bytes.max(1) as f64).min(1.0);
        let copy_share = 1.0 - READ_SHARE - CHECK_SHARE - STAGE_SHARE;
        let progress =
            (READ_SHARE * read + CHECK_SHARE * check + STAGE_SHARE * stage + copy_share * copy)
                .min(0.99);
        if let Some(log) = &dev {
            let ms = started.elapsed().as_millis();
            let tag = if wait == WAIT_TIMEOUT {
                "sample"
            } else {
                "end"
            };
            dev_log(
                log,
                &format!(
                    "{tag} ms={ms} reads={reads} staged={staged} landed={landed} bar={progress:.3}"
                ),
            );
        }
        if progress > last {
            last = progress;
            let _ = proxy.send_event(UserEvent::Progress(progress));
        }
        if wait != WAIT_TIMEOUT {
            break;
        }
    }
}

fn dir_bytes(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => dir_bytes(&entry.path()),
            Ok(_) => entry.metadata().map_or(0, |meta| meta.len()),
            Err(_) => 0,
        })
        .sum()
}

const LOG_BYTES: u64 = 256 * 1024;

/// Setup's log, `%TEMP%\inkling-setup.log`: inkling's own folder may not exist yet. It holds what
/// setup did and Windows error numbers, never a path.
fn log(event: &str) {
    let path = env::temp_dir().join("inkling-setup.log");
    let full = fs::metadata(&path).is_ok_and(|info| info.len() >= LOG_BYTES);
    let mut options = OpenOptions::new();
    options.create(true).write(true);
    if full {
        options.truncate(true);
    } else {
        options.append(true);
    }
    let Ok(mut file) = options.open(path) else {
        return;
    };
    let mut now: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetSystemTime(&mut now) };
    let _ = writeln!(
        file,
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}Z  {event}",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
    );
}

fn reason(error: &io::Error) -> String {
    match error.raw_os_error() {
        Some(code) => format!("error={:?}  code={code}", error.kind()),
        None => format!("error={:?}", error.kind()),
    }
}

fn dev_log(dir: &Path, line: &str) {
    let path = dir.join("progress.log");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

fn install_dir(args: &[OsString]) -> Option<PathBuf> {
    install_dir_arg(args).or_else(|| {
        env::var_os("LOCALAPPDATA")
            .map(|local| PathBuf::from(local).join("Programs").join("inkling"))
    })
}

fn app_exe(args: &[OsString]) -> Option<PathBuf> {
    Some(install_dir(args)?.join("inkling.exe"))
}

fn install_dir_arg(args: &[OsString]) -> Option<PathBuf> {
    let mut dir = None;
    for arg in args {
        let text = arg.to_string_lossy();
        if text
            .get(..3)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("/d="))
        {
            if let Some(value) = text.get(3..) {
                if !value.is_empty() {
                    dir = Some(PathBuf::from(value));
                }
            }
        }
    }
    dir
}

fn spawn_app(exe: &Path) {
    let _ = Command::new(exe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(DETACHED_PROCESS)
        .spawn();
}

fn js_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
