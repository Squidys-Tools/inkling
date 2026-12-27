//! The library service in Rust: the port of `apps/desktop/src/service`, which owns the library, its
//! jobs, the captures that arrive from outside and what a browser reaches. It speaks the same
//! socket protocol, and `tools/contract` holds it to the TypeScript service's answers. With
//! `--serve` it is a self-hosted library, as `packages/library/src/serve.ts` runs one.

mod agent;
mod app;
mod capture;
mod cards;
mod colors;
mod database;
mod download;
mod epub;
mod export;
mod files;
mod fingerprint;
mod fonts;
mod formats;
mod http;
mod import;
mod inbox;
mod index;
mod jobs;
mod kinds;
mod lanes;
mod links;
mod log;
mod meaning;
mod memory;
mod models;
mod ocr;
mod page;
mod pdf;
mod pictures;
mod public;
mod queue;
mod reader;
mod receiver;
mod results;
mod rpc;
mod schema;
mod screenshots;
mod search;
mod socket;
mod spaces;
mod subjects;
mod text;
mod thumbnail;
mod typos;
mod web;
mod wire;
mod writes;

use crate::app::{App, Helpers};
use crate::database::Library;
use crate::rpc::Caller;
use serde_json::json;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;

struct Options {
    library_directory: PathBuf,
    /// Which build of inkling this is, told to whoever connects.
    build: String,
    helpers: Helpers,
    programs: database::Programs,
    /// Signs out every browser of a self-hosted library.
    has_new_link: bool,
}

fn options() -> Result<Options, String> {
    let mut arguments = std::env::args_os().skip(1);
    let (mut library_directory, mut build) = (None, None);
    let mut helpers = Helpers::default();
    let mut programs = database::Programs::default();
    let (mut is_served, mut has_new_link) = (false, false);
    let mut listen = web::Listen {
        host: "127.0.0.1".into(),
        port: None,
        public_url: None,
    };
    while let Some(mut flag) = arguments.next() {
        // `--port=80` is `--port 80`.
        let joined = flag
            .to_str()
            .filter(|flag| flag.starts_with("--"))
            .and_then(|flag| flag.split_once('='))
            .map(|(name, value)| (OsString::from(name), OsString::from(value)));
        let mut value = None;
        if let Some((name, given)) = joined {
            (flag, value) = (name, Some(given));
        }
        match flag.to_str() {
            Some("--serve" | "--new-link") if value.is_some() => {
                return Err(format!("{} takes no value", flag.to_string_lossy()));
            }
            Some("--serve") => {
                is_served = true;
                continue;
            }
            Some("--new-link") => {
                has_new_link = true;
                continue;
            }
            _ => {}
        }
        let value = value
            .or_else(|| arguments.next())
            .ok_or_else(|| format!("{} needs a value", flag.to_string_lossy()))?;
        match flag.to_str() {
            Some("--library-directory") => library_directory = Some(PathBuf::from(value)),
            Some("--renderer-directory") => {
                programs.renderer_directory = Some(PathBuf::from(value));
            }
            Some("--pictures-directory") => {
                programs.pictures_directory = Some(PathBuf::from(value));
            }
            Some("--build") => build = value.into_string().ok(),
            // Each of these is given once for the program and once for each of its arguments.
            Some("--app") => helpers.app.push(value),
            Some("--tray") => helpers.tray.push(value),
            Some("--text-model") => programs.text_model = Some(PathBuf::from(value)),
            Some("--model-runtime") => programs.models.runtime = Some(PathBuf::from(value)),
            Some("--model-cache-directory") => programs.models.cache = Some(PathBuf::from(value)),
            Some("--bundled-model-directory") => {
                programs.models.bundled = Some(PathBuf::from(value));
            }
            Some("--host") => listen.host = value.to_string_lossy().into_owned(),
            Some("--port") => {
                let port = value
                    .to_str()
                    .filter(|port| port.bytes().all(|digit| digit.is_ascii_digit()))
                    .and_then(|port| port.parse().ok());
                listen.port = Some(port.ok_or_else(|| {
                    format!(
                        "--port must be a port number, not {}",
                        value.to_string_lossy()
                    )
                })?);
            }
            Some("--public-url") => {
                let given = value.to_string_lossy();
                let url = url::Url::parse(&given)
                    .ok()
                    .filter(|url| matches!(url.scheme(), "http" | "https"));
                listen.public_url = Some(url.ok_or_else(|| {
                    format!("--public-url must be an http or https URL, not {given}")
                })?);
            }
            Some("--web-stand-in") => programs.web_stand_in = value.into_string().ok(),
            Some("--reader-stand-in") => reader::stand_in_at(value.into()),
            Some("--app-version") => {
                programs.app_version = value.to_string_lossy().into_owned();
            }
            _ => return Err(format!("unknown argument {}", flag.to_string_lossy())),
        }
    }
    let library_directory = library_directory.ok_or("--library-directory is required")?;
    if is_served {
        let renderer = programs.renderer_directory.as_ref();
        if !renderer.is_some_and(|renderer| renderer.join("index.html").is_file()) {
            return Err("--renderer-directory must hold inkling's built page".into());
        }
        programs.listen = Some(listen);
        build.get_or_insert_with(|| programs.app_version.clone());
        let models = &mut programs.models.cache;
        models.get_or_insert_with(|| library_directory.join("models"));
    }
    Ok(Options {
        library_directory,
        build: build.ok_or("--build is required")?,
        helpers,
        programs,
        has_new_link,
    })
}

/// How long a service that was told to stop has. A step that hangs must not leave a process
/// nobody can see holding the library.
const STOP: Duration = Duration::from_secs(30);

const LAST_RECORDS: Duration = Duration::from_secs(2);

/// Serves one connection for as long as it lasts.
async fn client(
    mut stream: Box<dyn socket::Stream>,
    app: Rc<App>,
    library: Option<Rc<Library>>,
    identity: Rc<wire::Identity>,
) {
    let Ok(Some(role)) = wire::accept(&mut stream, &identity).await else {
        return;
    };
    // However one ends, the connection is finished.
    let _ = match (role.as_str(), library) {
        ("host", library) => app::serve(stream, app, library).await,
        ("library", Some(library)) => rpc::serve(stream, library, Caller::App).await,
        ("agent", Some(library)) => {
            let _here = app.agent_came();
            rpc::serve(stream, library, Caller::Agent).await
        }
        // Closing tells an AI tool that nothing here will ever answer.
        ("agent", None) => Ok(()),
        // A library that did not open answers nothing, and the app says why.
        (_, None) => tokio::io::copy(&mut stream, &mut tokio::io::sink())
            .await
            .map(drop),
        _ => Ok(()),
    };
}

/// Starts everything the library runs by itself.
fn start(library: &Rc<Library>) -> Result<(), String> {
    lanes::start(library)?;
    screenshots::load(library);
    tokio::task::spawn_local(index::build(library.clone()));
    tokio::task::spawn_local(models::close_when_idle(library.clone()));
    let opening = library.clone();
    tokio::task::spawn_local(async move { web::status(&opening).await });
    if library.programs.pictures_directory.is_some() {
        inbox::queue(library);
        tokio::task::spawn_local(screenshots::run(library.clone()));
        let receiving = library.clone();
        tokio::task::spawn_local(async move { receiver::start(&receiving).await });
    }
    Ok(())
}

/// Says on the terminal how to reach a self-hosted library.
async fn say_link(library: &Rc<Library>, directory: &Path, is_new: bool) -> Result<(), String> {
    let access = if is_new {
        web::reset(library)
            .await
            .map_err(|error| error.to_string())?
    } else {
        web::status(library).await
    };
    let Some(url) = access["url"].as_str() else {
        let error = access["error"].as_str();
        return Err(error.unwrap_or("inkling could not open web access").into());
    };
    // Never in the log, since the link is a secret.
    println!("inkling is serving the library in {}", directory.display());
    println!("Open this link in a browser to sign it in. Anyone with it can open your library:");
    println!("  {url}");
    if is_new {
        println!("Browsers signed in with an older link are signed out.");
    }
    Ok(())
}

/// Settles when the computer or a person ends the process.
#[cfg_attr(not(unix), expect(unused_variables))]
async fn ended(has_app: bool) {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        // Closing the terminal the app was started from must not take the library with it.
        let hang_up = signal(SignalKind::hangup());
        if let (Ok(mut hung_up), Ok(mut terminated)) = (hang_up, signal(SignalKind::terminate())) {
            tokio::select! {
                _ = terminated.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
                () = async { while hung_up.recv().await.is_some() && has_app {} } => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

/// Leaves beside the library what the `inkling` command needs to start the next service, as
/// `writeServiceLaunch` in `apps/desktop/src/service/launch.ts` does.
fn note_launch(directory: &Path, options: &Options) {
    let programs = &options.programs;
    let (Some((app, arguments)), Some(pictures)) = (
        options.helpers.app.split_first(),
        &programs.pictures_directory,
    ) else {
        return;
    };
    let launch = json!({
        "appExecutable": app.to_string_lossy(),
        "appArguments": arguments.iter().map(|part| part.to_string_lossy()).collect::<Vec<_>>(),
        "picturesDirectory": pictures.to_string_lossy(),
        "packaged": programs.models.bundled.is_some(),
    });
    let path = directory.join("service-launch.json");
    if let Err(error) = files::write_private(&path, &launch.to_string()) {
        log::failed("how to start the service was not noted", &error);
    }
}

async fn run(directory: &Path, options: Options) -> Result<(), String> {
    let is_served = options.programs.listen.is_some();
    let cannot_run = |error: io::Error| {
        log::error("the library service cannot listen", &error);
        format!("the library service cannot run: {error}")
    };
    // Whoever holds the address has the library, so nothing is opened before that.
    let Some(mut listener) = socket::Listener::bind(directory)
        .await
        .map_err(cannot_run)?
    else {
        if is_served {
            return Err("another inkling has this library open".into());
        }
        return Ok(());
    };
    let token =
        wire::service_token(directory).map_err(|error| format!("no service token: {error}"))?;
    let identity = Rc::new(wire::Identity {
        token,
        build: options.build.clone(),
        pid: std::process::id(),
        is_served,
    });
    let logs = directory.join("logs");
    let has_closed = log::last_run_closed(&logs);
    let records = log::open(&logs);
    if is_served {
        log::echo();
        log::info(
            "inkling started",
            json!({ "version": options.programs.app_version, "selfHosted": true,
                "system": format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH) }),
        );
        if has_closed == Some(false) {
            log::warn("the last run ended without closing", json!({}));
        }
    }
    log::info(
        "library process started",
        json!({ "at": log::since_start(), "pid": identity.pid }),
    );
    let has_app = !options.helpers.app.is_empty();
    note_launch(directory, &options);
    let app = App::new(options.helpers);
    let forwarded = tokio::task::spawn_local(app::forward_log(app.clone(), records));
    let opened = database::open(directory, options.programs, app.clone())
        .map(Rc::new)
        .and_then(|library| start(&library).map(|()| library));
    let library = match opened {
        Ok(library) => Some(library),
        Err(reason) => {
            log::error("the library stopped", &reason);
            if !has_app {
                if is_served {
                    log::info("inkling closed", json!({ "code": 1 }));
                }
                return Err(reason);
            }
            // It stays, so that the app shows why instead of starting it again.
            app.cannot_open(&reason);
            None
        }
    };
    let link = match &library {
        Some(library) if is_served => say_link(library, directory, options.has_new_link).await,
        _ => Ok(()),
    };
    let serve = async {
        loop {
            let stream = listener.accept().await?;
            let (app, library) = (app.clone(), library.clone());
            tokio::task::spawn_local(client(stream, app, library, identity.clone()));
        }
    };
    let served: io::Result<()> = tokio::select! {
        failed = serve => failed,
        () = app.finished(library.as_deref()) => Ok(()),
        () = ended(!is_served) => Ok(()),
        // Nobody could reach it.
        () = std::future::ready(()), if link.is_err() => Ok(()),
    };
    std::thread::spawn(|| {
        std::thread::sleep(STOP);
        std::process::exit(1);
    });
    if let Some(library) = library {
        library.screenshots.close().await;
        library.receiver.close().await;
        library.inbox.close().await;
        web::close(&library).await;
    }
    log::info("library process closed", json!({}));
    // The app has the log until this process hangs up, and may be too busy closing to write it.
    log::finish();
    let _ = tokio::time::timeout(LAST_RECORDS, forwarded).await;
    if is_served {
        log::info(
            "inkling closed",
            json!({ "code": i32::from(link.is_err()) }),
        );
    }
    link.and(served.map_err(cannot_run))
}

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    match arguments.next() {
        Some(first) if first == page::READ_PAGE => {
            return page::read_here();
        }
        Some(first) if first == models::RUN_MODEL => return models::run_here(arguments.collect()),
        Some(first) if first == formats::DRAW => return formats::draw_here(lanes::small_of_any),
        Some(first) if first == ocr::READ_TEXT => return ocr::read_here(arguments.next()),
        Some(first) if first == pdf::READ_PDF => return pdf::read_here(),
        _ => {}
    }
    let ended = options().and_then(|options| {
        let directory = socket::resolve(&options.library_directory)
            .map_err(|error| format!("the library folder could not be found: {error}"))?;
        if options.programs.listen.is_some() {
            std::fs::create_dir_all(&directory)
                .map_err(|error| format!("the library folder could not be made: {error}"))?;
        }
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| error.to_string())?;
        // Every task ends with it, and closing their connections is how the app learns that the
        // library is closed.
        let ended = tokio::task::LocalSet::new().block_on(&runtime, run(&directory, options));
        runtime.shutdown_background();
        ended
    });
    match ended {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("inkling library: {message}");
            ExitCode::FAILURE
        }
    }
}
