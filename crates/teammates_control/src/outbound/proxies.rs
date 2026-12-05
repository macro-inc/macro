//! The `proxies` area over `team_agents`' [`ProxyAdmin`].

#[cfg(test)]
mod test;

use team_agents::domain::browser_proxies::BrowserProxyService;
use team_agents::domain::models::TeamAgentError;
use team_agents::domain::proxy_admin::{ProxyAdmin, ProxyAdminError, ProxyCommand, ProxyOutcome};

use crate::domain::{AdminError, ProxiesArea};

impl<Pool: BrowserProxyService + 'static> ProxiesArea for ProxyAdmin<Pool> {
    async fn run(&self, command: ProxyCommand) -> Result<ProxyOutcome, AdminError> {
        ProxyAdmin::run(self, command).await.map_err(admin_error)
    }
}

fn admin_error(error: ProxyAdminError) -> AdminError {
    match error {
        ProxyAdminError::List(message) => AdminError::Invalid { message },
        ProxyAdminError::Pool(error) => {
            // The pool's errors never quote a list; log the kind of failure.
            tracing::error!(error = ?error, "proxy pool command failed");
            match error {
                TeamAgentError::Forbidden(_) => AdminError::Refused {
                    message: error.to_string(),
                },
                TeamAgentError::ImportContended => AdminError::Conflict {
                    message: error.to_string(),
                },
                _ => AdminError::Internal,
            }
        }
    }
}
