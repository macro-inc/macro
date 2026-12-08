//! `teammates_admin status`: the environment at a glance: the desired
//! runtime, every host and the proxy pool's counts, each read through the
//! control plane. A failed read leaves a section unavailable and reports why
//! on stderr.

use std::time::Duration;

use hosted_runtimes_core::host_admin::{HostCommand, HostOutcome};
use hosted_runtimes_core::runtime_admin::{RuntimeCommand, RuntimeOutcome};
use serde::Serialize;
use team_agents_core::proxy_admin::{ProxyCommand, ProxyOutcome};
use teammates_control_core::{AdminCommand, AdminOutcome};

use crate::cli::{Context, Exit, Failure, Outcome};
use crate::control_plane::ControlPlane;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// One section's data or its availability status.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Section<Read> {
    /// What was read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read: Option<Read>,
    /// The section's availability status if its read failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl<Read> Section<Read> {
    fn of(section: &str, read: Result<Read, Failure>) -> Self {
        match read {
            Ok(read) => Self {
                read: Some(read),
                error: None,
            },
            Err(failure) => {
                eprintln!("{section}: {}", failure.report);
                Self {
                    read: None,
                    error: Some("unavailable".to_owned()),
                }
            }
        }
    }

    fn show(&self, title: &str, human: impl FnOnce(&Read) -> String) -> String {
        let body = match (&self.read, &self.error) {
            (Some(read), _) => human(read),
            (None, Some(error)) => error.clone(),
            (None, None) => String::new(),
        };
        format!("{title}\n{body}")
    }
}

/// The environment at a glance.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// The desired runtime.
    pub runtime: Section<RuntimeOutcome>,
    /// Every host.
    pub hosts: Section<HostOutcome>,
    /// The proxy pool.
    pub proxies: Section<ProxyOutcome>,
}

/// Run `status`.
pub async fn run(context: Context) -> Outcome {
    let control_plane = ControlPlane::new(REQUEST_TIMEOUT, context.env)?;
    let (runtime, hosts, proxies) = tokio::join!(
        control_plane.run(&AdminCommand::Runtime(RuntimeCommand::Desired {})),
        control_plane.run(&AdminCommand::Hosts(HostCommand::List {})),
        control_plane.run(&AdminCommand::Proxies(ProxyCommand::Status {})),
    );
    let status = Status {
        runtime: Section::of(
            "runtime",
            runtime.and_then(|outcome| match outcome {
                AdminOutcome::Runtime(outcome) => Ok(outcome),
                other => Err(another(&other)),
            }),
        ),
        hosts: Section::of(
            "hosts",
            hosts.and_then(|outcome| match outcome {
                AdminOutcome::Hosts(outcome) => Ok(outcome),
                other => Err(another(&other)),
            }),
        ),
        proxies: Section::of(
            "proxies",
            proxies.and_then(|outcome| match outcome {
                AdminOutcome::Proxies(outcome) => Ok(outcome),
                other => Err(another(&other)),
            }),
        ),
    };
    context.print(&status, |status| {
        [
            status.runtime.show("RUNTIME", crate::runtime::human),
            status.hosts.show("HOSTS", |outcome| match outcome {
                HostOutcome::Hosts { hosts } => crate::hosts::hosts_table(hosts),
                other => format!("{other:?}"),
            }),
            status.proxies.show("PROXIES", |outcome| match outcome {
                ProxyOutcome::Counts { counts } => crate::proxies::counts_line(counts),
                other => format!("{other:?}"),
            }),
        ]
        .join("\n\n")
    })?;
    if status.runtime.error.is_some()
        || status.hosts.error.is_some()
        || status.proxies.error.is_some()
    {
        return Err(Failure::new(
            Exit::Unavailable,
            rootcause::report!("part of the status could not be read"),
        ));
    }
    Ok(())
}

fn another(outcome: &AdminOutcome) -> Failure {
    Failure::failed(format!(
        "the harness answered another area's outcome: {outcome:?}"
    ))
}
