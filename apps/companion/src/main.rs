#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use inkling_companion::cli::{parse_args, usage, CliParse};
use inkling_companion::hotkeys::prove_registration;
use inkling_companion::http::{start, ServerConfig};
use inkling_companion::launcher::{CommandInklingLauncher, InklingLauncher};
use inkling_companion::log;
use inkling_companion::tray::{action_for_menu_id, build_tray, TrayAction};
use inkling_companion::COMPANION_PORT;
use std::process::ExitCode;
use std::sync::Arc;
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::run_return::EventLoopExtRunReturn;
use tray_icon::menu::MenuEvent;

enum CompanionEvent {
    Menu(MenuEvent),
    Quit,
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
    log::info(if options.wake {
        "companion started, opens inkling for each capture"
    } else {
        "companion started, keeps captures until inkling opens"
    });

    let mut event_loop = EventLoopBuilder::<CompanionEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let menu_proxy = proxy.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = menu_proxy.send_event(CompanionEvent::Menu(event));
    })));

    let launcher: Arc<dyn InklingLauncher> = Arc::new(CommandInklingLauncher::new(
        options.inkling_executable,
        options.library_directory.clone(),
    ));
    let quit_proxy = proxy.clone();
    let mut server = start(ServerConfig {
        library_directory: options.library_directory,
        launcher: Arc::clone(&launcher),
        wake: options.wake,
        port: COMPANION_PORT,
        quit: Arc::new(move || {
            let _ = quit_proxy.send_event(CompanionEvent::Quit);
        }),
    })
    .map_err(|error| {
        log::warn("the capture receiver could not start", Some(&error));
        format!("the capture receiver could not start on 127.0.0.1:{COMPANION_PORT}: {error}")
    })?;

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
            Event::UserEvent(CompanionEvent::Quit) => *control_flow = ControlFlow::Exit,
            _ => {}
        }
    });
    server.stop();
    if exit_code == 0 {
        log::info("companion closed");
        Ok(())
    } else {
        log::warn("the tray stopped unexpectedly", None);
        Err(format!("the tray event loop exited with code {exit_code}"))
    }
}
