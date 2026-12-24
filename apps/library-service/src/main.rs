//! The library service in Rust: the first piece of the port of `apps/desktop/src/service`.
//! It speaks the same socket protocol, and answers the calls about items, files, Spaces, search
//! and queued jobs. The app does not start it yet; `tools/contract` holds it to the TypeScript
//! service's answers.

mod cards;
mod colors;
mod database;
mod export;
mod files;
mod fingerprint;
mod import;
mod index;
mod jobs;
mod kinds;
mod lanes;
mod links;
mod log;
mod meaning;
mod pictures;
mod queue;
mod results;
mod rpc;
mod search;
mod socket;
mod spaces;
mod subjects;
mod text;
mod typos;
mod web;
mod wire;
mod worker;
mod writes;

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;

struct Options {
    library_directory: PathBuf,
    /// Which build of inkling this is, told to whoever connects.
    build: String,
    /// The program that runs the model worker and its arguments. Without it, jobs wait for a
    /// worker that something else starts.
    worker: Vec<OsString>,
    /// The built page a browser gets.
    renderer_directory: Option<PathBuf>,
    programs: database::Programs,
}

fn options() -> Result<Options, String> {
    let mut arguments = std::env::args_os().skip(1);
    let (mut library_directory, mut build, mut renderer_directory) = (None, None, None);
    let mut worker = Vec::new();
    let mut programs = database::Programs::default();
    while let Some(flag) = arguments.next() {
        let value = arguments
            .next()
            .ok_or_else(|| format!("{} needs a value", flag.to_string_lossy()))?;
        match flag.to_str() {
            Some("--library-directory") => library_directory = Some(PathBuf::from(value)),
            Some("--build") => build = value.into_string().ok(),
            Some("--renderer-directory") => renderer_directory = Some(PathBuf::from(value)),
            Some("--worker") => worker.push(value),
            Some("--migrate") => programs.migrate.push(value),
            Some("--app-version") => {
                programs.app_version = value.to_string_lossy().into_owned();
            }
            _ => return Err(format!("unknown argument {}", flag.to_string_lossy())),
        }
    }
    Ok(Options {
        library_directory: library_directory.ok_or("--library-directory is required")?,
        build: build.ok_or("--build is required")?,
        worker,
        renderer_directory,
        programs,
    })
}

fn run() -> Result<(), String> {
    let options = options()?;
    let directory = socket::resolve(&options.library_directory)
        .map_err(|error| format!("the library folder could not be found: {error}"))?;
    log::open(&directory.join("logs"));
    let web = web::Host::new(&directory, options.renderer_directory);
    let library = Rc::new(database::open(&directory, options.programs, web)?);
    let token =
        wire::service_token(&directory).map_err(|error| format!("no service token: {error}"))?;
    let identity = Rc::new(wire::Identity {
        token,
        build: options.build,
        pid: std::process::id(),
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let holds = {
        let library = library.clone();
        move || {
            lanes::start(&library).map_err(std::io::Error::other)?;
            tokio::task::spawn_local(index::build(library.clone()));
            tokio::task::spawn_local(meaning::warm(library.clone()));
            tokio::task::spawn_local(async move { web::status(&library).await });
            if !options.worker.is_empty() {
                tokio::task::spawn_local(worker::keep_running(options.worker));
            }
            Ok(())
        }
    };
    tokio::task::LocalSet::new()
        .block_on(
            &runtime,
            socket::serve(&directory, library, identity, holds),
        )
        .map_err(|error| format!("the library service cannot run: {error}"))
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("inkling library: {message}");
            ExitCode::FAILURE
        }
    }
}
