//! Internal-RPC certificates: every service that serves or calls an
//! internal gRPC API gets a leaf of the development CA naming it
//! (`spiffe://macro.com/local/<service>`), issued at stack-up, and trusts
//! the CA. Deployed services get the same from their environment's CA
//! through Doppler; a container's `environment:` here wins over that and
//! over the boot stubs.

use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, ensure};

use super::instance::Instance;
use super::inventory::CODE_EXECUTION_SERVICE;
use super::{proxy, repo_root};

#[cfg(test)]
mod test;

/// The variables a service reads its internal-RPC credentials from.
pub const CERTIFICATE_VAR: &str = "INTERNAL_RPC_CERTIFICATE";
pub const PRIVATE_KEY_VAR: &str = "INTERNAL_RPC_PRIVATE_KEY";
pub const CA_BUNDLE_VAR: &str = "INTERNAL_RPC_CA_BUNDLE";

/// The opt-in worker uses the static Compose build rather than staged binaries.
pub const SLACK_IMPORT_WORKER_CONTAINER: &str = "slack_import_worker";

/// A service with an internal-RPC identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RpcService {
    Authentication,
    Email,
    Calendar,
    DocumentStorage,
    AgentHarness,
    SearchProcessing,
    SlackImportWorker,
    CodeExecution,
}

impl RpcService {
    pub const ALL: [Self; 8] = [
        Self::Authentication,
        Self::Email,
        Self::Calendar,
        Self::DocumentStorage,
        Self::AgentHarness,
        Self::SearchProcessing,
        Self::SlackImportWorker,
        Self::CodeExecution,
    ];

    /// The service's name in its identity.
    pub fn name(self) -> &'static str {
        match self {
            Self::Authentication => "authentication-service",
            Self::Email => "email-service",
            Self::Calendar => "calendar-service",
            Self::DocumentStorage => "document-storage-service",
            Self::AgentHarness => "agent-harness-service",
            Self::SearchProcessing => "search-processing-service",
            Self::SlackImportWorker => "slack-import-worker",
            Self::CodeExecution => "code-execution-service",
        }
    }

    /// The identity a container of the stack runs as, by its compose name:
    /// the email pub/sub workers are the email service.
    pub fn of_container(compose_name: &str) -> Option<Self> {
        match compose_name {
            "authentication-service" => Some(Self::Authentication),
            "email_service" | "email_pubsub_workers" => Some(Self::Email),
            "calendar_service" => Some(Self::Calendar),
            "document_storage_service" => Some(Self::DocumentStorage),
            "agent_harness_service" => Some(Self::AgentHarness),
            "search_processing_service" => Some(Self::SearchProcessing),
            SLACK_IMPORT_WORKER_CONTAINER => Some(Self::SlackImportWorker),
            CODE_EXECUTION_SERVICE => Some(Self::CodeExecution),
            _ => None,
        }
    }
}

/// One service's leaf, its key, and the CA bundle, as PEM.
pub struct Credentials {
    pub certificate: String,
    pub private_key: String,
    pub ca_bundle: String,
}

impl Credentials {
    /// The service's environment variables.
    pub fn env(&self) -> [(&'static str, &str); 3] {
        [
            (CERTIFICATE_VAR, self.certificate.as_str()),
            (PRIVATE_KEY_VAR, self.private_key.as_str()),
            (CA_BUNDLE_VAR, self.ca_bundle.as_str()),
        ]
    }
}

/// Untracked, per-instance leaf directory.
pub fn certs_dir(instance: &Instance) -> PathBuf {
    instance.artifact_dir().join("internal-rpc")
}

/// Issue a fresh leaf for every [`RpcService`] under `dir`, keeping the
/// checked-in CA unchanged. Holds a lock on `dir` throughout, so a concurrent
/// `gen-compose` or `validate-local-compose` for the same instance can't
/// replace a key between signing its certificate and reading it back.
pub fn issue_into(dir: &Path) -> Result<BTreeMap<RpcService, Credentials>> {
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let lock_path = dir.join("issue.lock");
    let lock =
        File::create(&lock_path).with_context(|| format!("creating {}", lock_path.display()))?;
    lock.lock()
        .with_context(|| format!("locking {}", lock_path.display()))?;
    let ca_bundle = std::fs::read_to_string(proxy::ca_pem()).context("reading the local CA")?;
    RpcService::ALL
        .into_iter()
        .map(|service| {
            let service_dir = dir.join(service.name());
            let output = Command::new("bash")
                .arg(repo_root().join("infra/local/certs/issue-internal-rpc.sh"))
                .arg(&service_dir)
                .arg(service.name())
                .output()
                .context("issuing an internal RPC certificate")?;
            ensure!(
                output.status.success(),
                "issuing the internal RPC certificate of {}: {}",
                service.name(),
                String::from_utf8_lossy(&output.stderr)
            );
            let read = |file: &str| {
                std::fs::read_to_string(service_dir.join(file))
                    .with_context(|| format!("reading {}/{file}", service_dir.display()))
            };
            Ok((
                service,
                Credentials {
                    certificate: read("certificate.pem")?,
                    private_key: read("private-key.pem")?,
                    ca_bundle: ca_bundle.clone(),
                },
            ))
        })
        .collect()
}

/// Issue this instance's leaves (see [`issue_into`]).
pub fn issue(instance: &Instance) -> Result<BTreeMap<RpcService, Credentials>> {
    issue_into(&certs_dir(instance))
}
