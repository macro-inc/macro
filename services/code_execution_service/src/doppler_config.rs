//! Checks that the service's Doppler configs (`dev`, `prd`) hold everything
//! it loads at startup: its internal RPC leaf certificate and `Config`.
//!
//! Every value in them is written by Pulumi, which the deploy applies before
//! the service (`deploy_all_services.yml`, "Apply platform stacks"): the
//! project and its configs by `doppler-projects`, the certificate by
//! `internal-pki`. Until the first deploy that carries the service has run,
//! the project doesn't exist; then this checks that those stacks declare it
//! and that its `Config` needs no Doppler value at all, so nothing in it is
//! left for a person to set. Once the project exists, it checks the live
//! configs.

use code_execution_service::doppler_bootstrap::{Bootstrap, bootstrap};
use doppler_config::{DopplerConfig, DopplerConfigError};

const DOPPLER_PROJECT: &str = "code-execution-service";

#[tokio::main]
async fn main() -> Result<(), rootcause::Report> {
    for environment in ["dev", "prd"] {
        let config = DopplerConfig::builder()
            .token_from_env("DOPPLER_TOKEN")
            .project(DOPPLER_PROJECT)
            .config(environment)
            .build()
            .map_err(|error| rootcause::report!("doppler {environment}: {error}"))?;
        match config.load_raw().await {
            Err(DopplerConfigError::ResponseStatus { status, .. }) if status.as_u16() == 404 => {
                match bootstrap(
                    DOPPLER_PROJECT,
                    include_str!("../../../infra/stacks/doppler-projects/index.ts"),
                    include_str!("../../../infra/stacks/internal-pki/doppler-projects.ts"),
                ) {
                    Bootstrap::Declared => {
                        println!(
                            "doppler {environment}: {DOPPLER_PROJECT} isn't created yet; the deploy's \
                             platform stacks create it and write its certificate, and its Config \
                             needs no other value"
                        );
                        continue;
                    }
                    Bootstrap::Missing(reason) => {
                        return Err(rootcause::report!("doppler {environment}: {reason}"));
                    }
                }
            }
            Err(error) => return Err(rootcause::report!("doppler {environment}: {error}")),
            Ok(_) => {}
        }
        config
            .load::<macro_rpc::tls::InternalRpcCredentials>()
            .await
            .map_err(|error| rootcause::report!("doppler {environment}: {error}"))?;
        config
            .load::<code_execution_service::config::Config>()
            .await
            .map_err(|error| rootcause::report!("doppler {environment}: {error}"))?;
    }
    Ok(())
}
