//! `connect-vendor-mocks`: the local stack's mock vendors, one per profile,
//! until SIGINT or SIGTERM. Writes the [`Manifest`](connect_vendor_mock::Manifest)
//! that Connect (`connect_server`) reads from `CONNECT_VENDOR_MOCKS`, and on
//! the way out shuts the mocks down and removes it. `connect/tooling/local.sh` runs it; by hand:
//! `cargo run -p connect_vendor_mock --bin connect-vendor-mocks -- --manifest <path>`.
//! Profiles and observations are found from the crate's own path, so the
//! working directory doesn't matter.

use std::{fs, path::PathBuf, process::ExitCode};

use clap::Parser;
use connect_vendor_mock::{
    MockFleet,
    fleet::{select_profiles, write_manifest},
    load_profiles, profiles_dir,
};
use tokio::signal::unix::{SignalKind, signal};

#[derive(Parser)]
struct Args {
    /// Where to write the manifest.
    #[arg(long)]
    manifest: PathBuf,
    /// An app to mock; repeat it. Every profile when none is given.
    #[arg(long)]
    app: Vec<String>,
    /// Enforce the profiles' rate limits. Off by default: the mock's clock
    /// moves only on `/__mock/advance`, so a window would never reopen.
    #[arg(long)]
    rate_limits: bool,
}

#[tokio::main]
async fn main() -> Result<ExitCode, rootcause::Report> {
    let args = Args::parse();
    let profiles = match select_profiles(load_profiles(&profiles_dir())?, &args.app) {
        Ok(profiles) => profiles,
        Err(reason) => {
            eprintln!("connect-vendor-mocks: {reason}");
            return Ok(ExitCode::from(2));
        }
    };
    let fleet = MockFleet::start(profiles, args.rate_limits).await;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;

    let manifest = fleet.manifest();
    write_manifest(&args.manifest, &manifest)?;
    eprintln!(
        "connect-vendor-mocks: {} apps, manifest {}",
        manifest.apps.len(),
        args.manifest.display()
    );

    tokio::select! {
        _ = interrupt.recv() => {}
        _ = terminate.recv() => {}
    }

    fleet.shutdown().await;
    match fs::remove_file(&args.manifest) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(ExitCode::SUCCESS)
}
