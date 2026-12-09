//! Validates this service's configuration against its Doppler `dev` and
//! `prd` configs, so a key missing there fails CI rather than a deploy.

#![recursion_limit = "256"]

use macro_env::Environment;

#[expect(dead_code, reason = "the config is only loaded here, never read")]
mod config;

const DOPPLER_PROJECT: &str = "event-stream-service";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    for environment in [Environment::Develop, Environment::Production] {
        doppler_config::DopplerConfig::builder()
            .token_from_env("DOPPLER_TOKEN")
            .config(environment.to_doppler_slug())
            .project(DOPPLER_PROJECT)
            .build()
            .map_err(|error| anyhow::anyhow!("invalid doppler client: {error:?}"))?
            .load::<config::Config>()
            .await?;
    }
    Ok(())
}
