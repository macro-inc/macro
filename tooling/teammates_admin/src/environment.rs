//! The environment a command acts on: `ENVIRONMENT`, as the environment's
//! Doppler config sets it for its services. Every command acts on exactly one
//! environment and owns nothing of another's.

use macro_service_urls::macro_env::Environment;

/// The environment from `ENVIRONMENT`; a missing or unknown one fails.
pub fn current() -> Result<Environment, rootcause::Report> {
    Environment::new_from_env().map_err(|error| rootcause::report!("{error}"))
}
