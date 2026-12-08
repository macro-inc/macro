use std::{env, ffi::OsStr, process::Command};

use agent_mailbox_outbound::deadsimple::ApiKey;

const API_HOST: &str = "https://api.doppler.com";
const PROJECT: &str = "email-service";

#[derive(serde::Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
struct Secrets {
    doppler_project: Secret,
    doppler_config: Secret,
    deadsimple_api_key: Secret,
}

#[derive(serde::Deserialize)]
struct Secret {
    computed: String,
}

pub(super) fn load_api_key(config: &str) -> Result<ApiKey, &'static str> {
    if env::var_os("DOPPLER_API_HOST").is_some_and(|host| host != OsStr::new(API_HOST)) {
        return Err("DOPPLER_API_HOST must use the canonical Doppler API.");
    }
    if env::var_os("DOPPLER_VERIFY_TLS").is_some_and(|value| value != OsStr::new("true")) {
        return Err("DOPPLER_VERIFY_TLS must enable TLS verification.");
    }

    // The explicit transport flags also override settings in the local
    // Doppler config. Capture both streams, even on failure.
    let output = Command::new("doppler")
        .args([
            "secrets",
            "get",
            "DOPPLER_PROJECT",
            "DOPPLER_CONFIG",
            "DEADSIMPLE_API_KEY",
            "--json",
            "--silent",
            "--no-check-version",
            "--api-host",
            API_HOST,
            "--no-verify-tls=false",
            "--project",
            PROJECT,
            "--config",
            config,
        ])
        .env_remove("DOPPLER_CONFIG")
        .env_remove("DOPPLER_PROJECT")
        .output()
        .map_err(|_| "Could not run Doppler. Install the Doppler CLI and authenticate.")?;
    if !output.status.success() {
        return Err("Could not read webhook credentials from the selected Doppler config.");
    }

    let secrets: Secrets = serde_json::from_slice(&output.stdout)
        .map_err(|_| "Invalid Doppler credential response.")?;
    // A service token may select its own project and config. Verify the
    // managed scope values returned with this key.
    if secrets.doppler_project.computed != PROJECT || secrets.doppler_config.computed != config {
        return Err("Doppler returned credentials from a different project or config.");
    }

    let key = secrets.deadsimple_api_key.computed;
    if key.is_empty() || key.chars().any(char::is_whitespace) {
        return Err("Invalid provider API key.");
    }
    Ok(ApiKey::new(key))
}
