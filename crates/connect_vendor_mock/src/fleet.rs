//! The local stack's running mock vendors and their manifest.

use std::{collections::BTreeMap, fs, io, path::Path};

use crate::{
    MockVendor, Profile,
    manifest::{
        CUSTOMER_CLIENT_ID, CUSTOMER_CLIENT_SECRET, Manifest, MockedApp, OWN_CLIENT_ID,
        OWN_CLIENT_SECRET,
    },
};

/// One live mock per selected profile. Dropping the fleet stops all servers.
pub struct MockFleet {
    mocks: BTreeMap<String, MockVendor>,
    api_only: BTreeMap<String, bool>,
}

/// Selects repeated `--app` values without starting an unknown profile.
/// An empty selection means every loaded profile.
pub fn select_profiles(
    profiles: BTreeMap<String, Profile>,
    apps: &[String],
) -> Result<BTreeMap<String, Profile>, String> {
    if apps.is_empty() {
        return Ok(profiles);
    }
    let mut selected = BTreeMap::new();
    for app in apps {
        let profile = profiles
            .get(app)
            .ok_or_else(|| format!("unknown app {app}"))?;
        selected.insert(app.clone(), profile.clone());
    }
    Ok(selected)
}

impl MockFleet {
    /// Starts and configures both local registration kinds for every app.
    pub async fn start(profiles: BTreeMap<String, Profile>, rate_limited: bool) -> Self {
        let mut mocks = BTreeMap::new();
        let mut api_only = BTreeMap::new();
        for (app, profile) in profiles {
            api_only.insert(app.clone(), profile.discovery.api_only);
            let connection = profile.discovery.connection_id.is_some();
            let mock = MockVendor::start(profile).await;
            let mock = if connection {
                mock
            } else {
                mock.with_client(OWN_CLIENT_ID, Some(OWN_CLIENT_SECRET))
                    .with_client(CUSTOMER_CLIENT_ID, Some(CUSTOMER_CLIENT_SECRET))
            };
            let mock = if rate_limited {
                mock
            } else {
                mock.without_rate_limit()
            };
            mocks.insert(app, mock);
        }
        Self { mocks, api_only }
    }

    /// The fleet's apps and their URLs, for `connect-vendor-mocks` to write.
    pub fn manifest(&self) -> Manifest {
        let apps = self
            .mocks
            .iter()
            .map(|(app, mock)| {
                (
                    app.clone(),
                    MockedApp {
                        origin: mock.uri(),
                        mcp_url: mock.mcp_url(),
                        authorization_url: mock.authorization_url(),
                        token_url: mock.token_url(),
                        revocation_url: mock.revocation_url(),
                        api_only: self.api_only[app],
                        control: mock.control_url(),
                        api_key: mock.api_key(),
                    },
                )
            })
            .collect();
        Manifest { apps }
    }

    /// Stops every mock and waits until each has stopped serving.
    pub async fn shutdown(self) {
        for mock in self.mocks.into_values() {
            mock.shutdown().await;
        }
    }
}

/// Publishes a complete manifest in one rename, so readers never see a
/// partially written JSON document.
pub fn write_manifest(path: &Path, manifest: &Manifest) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(manifest).map_err(io::Error::other)?;
    let temp = path.with_extension(format!("tmp-{:032x}", rand::random::<u128>()));
    if let Err(error) = fs::write(&temp, bytes) {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    Ok(())
}
