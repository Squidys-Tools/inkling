#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use inkling_companion::cli::{parse_args, usage, CliOptions, CliParse};
use inkling_companion::hotkeys::prove_registration;
use inkling_companion::launcher::InklingLauncher;
use inkling_companion::log;
use inkling_companion::tray::{action_for_menu_id, build_tray, TrayAction};
use std::io::{self, Read};
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::run_return::EventLoopExtRunReturn;
use tray_icon::menu::MenuEvent;

enum CompanionEvent {
    Menu(MenuEvent),
    /// The library service let go of the tray, or is gone.
    Released,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("inkling companion: {message}");
            ExitCode::from(1)
        }
    }
}

fn run() -> Result<(), String> {
    let arguments = std::env::args_os().skip(1).collect::<Vec<_>>();
    let options = match parse_args(arguments) {
        Ok(CliParse::Run(options)) => options,
        Ok(CliParse::Help) => {
            println!("{}", usage());
            return Ok(());
        }
        Err(error) => return Err(format!("{error}\n{}", usage())),
    };

    log::start(&options.library_directory);
    if options.tray {
        return show_tray(options);
    }
    // A sign-in entry or an installer from an earlier version starts this program, and
    // expects saves to be caught from then on: inkling does that itself now.
    log::info("starting inkling in the background");
    InklingLauncher::new(options.inkling_executable, options.library_directory)
        .launch(true)
        .map_err(|error| {
            log::warn("inkling could not start", Some(&error));
            format!("inkling could not start: {error}")
        })
}

/// The tray icon of the library service, which started this and holds its input open.
/// It exits cleanly when the user chooses Quit, and when that input closes.
fn show_tray(options: CliOptions) -> Result<(), String> {
    log::info("tray started");
    let mut event_loop = EventLoopBuilder::<CompanionEvent>::with_user_event().build();
    let menu_proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = menu_proxy.send_event(CompanionEvent::Menu(event));
    })));
    let released = event_loop.create_proxy();
    thread::Builder::new()
        .name("inkling-service-watch".to_string())
        .spawn(move || {
            let mut input = io::stdin().lock();
            let mut buffer = [0; 64];
            loop {
                match input.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            let _ = released.send_event(CompanionEvent::Released);
        })
        .map_err(|error| format!("the service could not be watched: {error}"))?;

    let launcher = InklingLauncher::new(options.inkling_executable, options.library_directory);
    let mut tray = None;
    let mut hotkeys_proved = false;
    let exit_code = event_loop.run_return(|event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => {
                if tray.is_none() {
                    match build_tray() {
                        Ok(icon) => tray = Some(icon),
                        Err(error) => {
                            log::warn("the tray icon is unavailable", None);
                            eprintln!("inkling companion: the tray icon is unavailable: {error}");
                        }
                    }
                }
                if !hotkeys_proved {
                    hotkeys_proved = true;
                    if let Err(error) = prove_registration() {
                        log::warn("the global hotkeys are unavailable", None);
                        eprintln!("inkling companion: the global-hotkey proof could not register: {error}");
                    }
                }
            }
            Event::UserEvent(CompanionEvent::Menu(event)) => {
                match action_for_menu_id(&event.id) {
                    Some(TrayAction::OpenInkling) => {
                        if let Err(error) = launcher.launch(false) {
                            log::warn("inkling could not start", Some(&error));
                        }
                    }
                    Some(TrayAction::Quit) => *control_flow = ControlFlow::Exit,
                    None => {}
                }
            }
            Event::UserEvent(CompanionEvent::Released) => *control_flow = ControlFlow::Exit,
            _ => {}
        }
    });
    if exit_code == 0 {
        log::info("tray closed");
        Ok(())
    } else {
        log::warn("the tray stopped unexpectedly", None);
        Err(format!("the tray event loop exited with code {exit_code}"))
    }
}
