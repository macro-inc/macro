use doppler_config::DopplerConfig;

use calendar_service::config::Config;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    for environment in ["dev", "prd"] {
        let config = DopplerConfig::builder()
            .token_from_env("DOPPLER_TOKEN")
            .project("calendar-service")
            .config(environment)
            .build()?;
        config.load::<Config>().await?;
    }
    Ok(())
}
