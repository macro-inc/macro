use doppler_config::DopplerConfig;

mod config;

use config::Config;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    for environment in ["dev", "prd"] {
        let config = DopplerConfig::builder()
            .token_from_env("DOPPLER_TOKEN")
            .project("slack-import-worker")
            .config(environment)
            .build()?;
        config
            .load::<Config>()
            .await?
            .worker()
            .map_err(|error| anyhow::anyhow!("{error}"))?;
    }
    Ok(())
}
