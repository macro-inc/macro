#![allow(unused)]
#![recursion_limit = "256"]

use clap::Parser;
use macro_env::Environment;

mod config;
#[path = "preview/config.rs"]
mod preview_config;
#[path = "scheduling/config.rs"]
mod scheduling_config;

const DOPPLER_PROJECT: &str = "agent-harness-service";

#[derive(Parser)]
struct Args {
    /// Validate only the dev config supplied by `doppler run`.
    #[arg(long)]
    dev_only: bool,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let dev = if args.dev_only {
        doppler_config::DopplerConfig::from_env()
    } else {
        doppler_config::DopplerConfig::builder()
            .token_from_env("DOPPLER_TOKEN")
            .config(Environment::Develop.to_doppler_slug())
            .project(DOPPLER_PROJECT)
            .build()
            .expect("able to grab doppler project")
    };

    validate_config(&dev, "dev").await?;
    dev.load::<preview_config::Config>().await?;
    dev.load::<scheduling_config::Config>().await?;
    dev.load::<agent_harness_service::cognition::config::Config>()
        .await?;

    if args.dev_only {
        println!("agent_harness_service dev config validated");
        return Ok(());
    }

    let prd = doppler_config::DopplerConfig::builder()
        .token_from_env("DOPPLER_TOKEN")
        .config(Environment::Production.to_doppler_slug())
        .project(DOPPLER_PROJECT)
        .build()
        .expect("able to grab doppler project");

    validate_config(&prd, "prd").await?;
    prd.load::<preview_config::Config>().await?;
    prd.load::<scheduling_config::Config>().await?;
    prd.load::<agent_harness_service::cognition::config::Config>()
        .await?;

    Ok(())
}

async fn validate_config(
    loader: &doppler_config::DopplerConfig,
    doppler_config_name: &str,
) -> anyhow::Result<()> {
    let config = loader.load::<config::Config>().await?;
    config.validate_fleet_selection()?;
    warn_unavailable_captcha(config.captcha_readiness(), doppler_config_name);
    match config.computers_fleet {
        Some(config::ComputerFleetKind::Firecracker) => {
            loader
                .load::<config::FirecrackerFleetSettings>()
                .await?
                .validate()?;
        }
        // Retired: attaches no fleet, so nothing to validate.
        Some(config::ComputerFleetKind::Incus) => {}
        Some(config::ComputerFleetKind::Docker) => {
            loader
                .load::<config::DockerFleetSettings>()
                .await?
                .validate()?;
        }
        None => {}
    }
    Ok(())
}

/// An optional capability's missing keys are a warning on the CI run, not a
/// failure: the service is healthy without them. Names only, never values.
fn warn_unavailable_captcha(readiness: config::CaptchaReadiness, doppler_config_name: &str) {
    if readiness.available() {
        return;
    }
    println!(
        "::warning title=agent-harness-service {doppler_config_name}: CAPTCHA solving unavailable::{} unset or empty in Doppler {DOPPLER_PROJECT}/{doppler_config_name}; agent teammates' solveCaptcha answers notConfigured and hands every check to a person",
        readiness.missing().join(" and "),
    );
}
