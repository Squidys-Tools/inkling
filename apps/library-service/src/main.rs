//! The library service in Rust: the first piece of the port of `apps/desktop/src/service`.
//! It speaks the same socket protocol, and answers the calls about items, Spaces, search
//! and queued jobs. The app does not start it yet; `tools/contract` holds it to the TypeScript service's
//! answers.

mod cards;
mod colors;
mod database;
mod jobs;
mod kinds;
mod lanes;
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
mod wire;
mod worker;
mod writes;

use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;

struct Options {
    library_directory: PathBuf,
    /// Which build of inkling this is, told to whoever connects.
    build: String,
}

fn options() -> Result<Options, String> {
    let mut arguments = std::env::args_os().skip(1);
    let (mut library_directory, mut build) = (None, None);
    while let Some(flag) = arguments.next() {
        let value = arguments
            .next()
            .ok_or_else(|| format!("{} needs a value", flag.to_string_lossy()))?;
        match flag.to_str() {
            Some("--library-directory") => library_directory = Some(PathBuf::from(value)),
            Some("--build") => build = value.into_string().ok(),
            _ => return Err(format!("unknown argument {}", flag.to_string_lossy())),
        }
    }
    Ok(Options {
        library_directory: library_directory.ok_or("--library-directory is required")?,
        build: build.ok_or("--build is required")?,
    })
}

fn run() -> Result<(), String> {
    let options = options()?;
    let directory = socket::resolve(&options.library_directory)
        .map_err(|error| format!("the library folder could not be found: {error}"))?;
    let library = Rc::new(database::open(&directory)?);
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
    let local = tokio::task::LocalSet::new();
    local.block_on(&runtime, async { lanes::start(&library) })?;
    local
        .block_on(&runtime, socket::serve(&directory, library, identity))
        .map_err(|error| format!("the library service cannot listen: {error}"))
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
