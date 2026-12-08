//! `teammates_admin hosts`: the Firecracker hosts, as the control plane's
//! `hosts` commands (`POST /internal/admin`): list them, register one (not
//! admitting), and edit a host's admission and overcommit settings. An edit
//! reads the host first and changes only the flags given; the harness
//! refuses it if the host changed since.

use std::path::PathBuf;
use std::time::Duration;

use hosted_runtimes_core::models::HostName;
use url::Url;

use hosted_runtimes_core::host_admin::{HostCommand, HostOutcome, HostSettings, HostState};
use teammates_control_core::{AdminCommand, AdminOutcome};

use crate::cli::{Context, Exit, Failure, Outcome};
use crate::confirm;
use crate::control_plane::ControlPlane;
use crate::table;

#[cfg(test)]
mod test;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, clap::Subcommand)]
pub enum HostCommandLine {
    /// Every host: its settings, what it reported and its computers.
    List,
    /// Register a Firecracker host, not admitting, with the measured
    /// overcommit defaults. Turn admitting on with `edit` once it reported
    /// its hardware.
    Register {
        /// Its name: the host's `networking.hostName`.
        #[arg(value_parser = HostName::try_new)]
        name: HostName,
        /// Its agent's base URL, `https://<externalAddress>:8444`.
        #[arg(long, value_parser = parse_endpoint)]
        endpoint: Url,
        /// Its agent's `server.crt` (PEM).
        #[arg(long)]
        certificate: PathBuf,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// One host and its settings.
    Show {
        /// The host's name.
        #[arg(value_parser = HostName::try_new)]
        host: HostName,
    },
    /// Change a host's settings; the ones not given stay as read.
    Edit {
        /// The host's name.
        #[arg(value_parser = HostName::try_new)]
        host: HostName,
        #[command(flatten)]
        changes: SettingsChanges,
        /// Check the edit and show the host as it would be; change nothing.
        #[arg(long)]
        dry_run: bool,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
}

fn parse_endpoint(value: &str) -> Result<Url, &'static str> {
    Url::parse(value)
        .ok()
        .filter(|url| url.scheme() == "https" && url.has_host())
        .ok_or("expected an HTTPS host endpoint")
}

/// The settings an `edit` changes; `None` keeps what was read.
#[derive(Debug, Clone, Default, PartialEq, Eq, clap::Args)]
pub struct SettingsChanges {
    /// Whether new purchases may be placed on it.
    #[arg(long)]
    pub admitting: Option<bool>,
    /// Fleet effects and wakes at once on it.
    #[arg(long)]
    pub max_concurrent_starts: Option<u32>,
    /// Awake vCPUs per vCPU past the reserve, in percent.
    #[arg(long)]
    pub cpu_allocation_percent: Option<u32>,
    /// Awake memory per GiB past the reserve, in percent.
    #[arg(long)]
    pub ram_allocation_percent: Option<u32>,
    /// vCPUs kept for the host.
    #[arg(long)]
    pub reserved_vcpus: Option<u32>,
    /// Memory in GiB kept for the host.
    #[arg(long)]
    pub reserved_memory_gib: Option<u32>,
    /// Computers sold per awake one.
    #[arg(long)]
    pub oversell_factor: Option<u32>,
    /// Relief stops under this share of memory.
    #[arg(long)]
    pub memory_low_watermark_percent: Option<u32>,
    /// No start at or above this share of memory.
    #[arg(long)]
    pub memory_high_watermark_percent: Option<u32>,
    /// No start may take memory past this share.
    #[arg(long)]
    pub memory_hard_ceiling_percent: Option<u32>,
    /// What a restored computer adds before it is measured, in MiB.
    #[arg(long)]
    pub start_resident_memory_mib: Option<u64>,
    /// Idle seconds before relief may hibernate a computer.
    #[arg(long)]
    pub minimum_idle_seconds: Option<u32>,
    /// How old a memory report may be and still admit starts, in seconds.
    #[arg(long)]
    pub memory_report_freshness_seconds: Option<u32>,
}

impl SettingsChanges {
    /// `read` with these changes.
    pub fn over(&self, read: HostSettings) -> HostSettings {
        HostSettings {
            admitting: self.admitting.unwrap_or(read.admitting),
            max_concurrent_starts: self
                .max_concurrent_starts
                .unwrap_or(read.max_concurrent_starts),
            cpu_allocation_percent: self
                .cpu_allocation_percent
                .unwrap_or(read.cpu_allocation_percent),
            ram_allocation_percent: self
                .ram_allocation_percent
                .unwrap_or(read.ram_allocation_percent),
            reserved_vcpus: self.reserved_vcpus.unwrap_or(read.reserved_vcpus),
            reserved_memory_gib: self.reserved_memory_gib.unwrap_or(read.reserved_memory_gib),
            oversell_factor: self.oversell_factor.unwrap_or(read.oversell_factor),
            memory_low_watermark_percent: self
                .memory_low_watermark_percent
                .unwrap_or(read.memory_low_watermark_percent),
            memory_high_watermark_percent: self
                .memory_high_watermark_percent
                .unwrap_or(read.memory_high_watermark_percent),
            memory_hard_ceiling_percent: self
                .memory_hard_ceiling_percent
                .unwrap_or(read.memory_hard_ceiling_percent),
            start_resident_memory_mib: self
                .start_resident_memory_mib
                .unwrap_or(read.start_resident_memory_mib),
            minimum_idle_seconds: self
                .minimum_idle_seconds
                .unwrap_or(read.minimum_idle_seconds),
            memory_report_freshness_seconds: self
                .memory_report_freshness_seconds
                .unwrap_or(read.memory_report_freshness_seconds),
        }
    }
}

/// The control plane command for `edit`, from the settings read.
fn edit(
    host: String,
    read: HostSettings,
    changes: &SettingsChanges,
    confirm: String,
    dry_run: bool,
) -> HostCommand {
    HostCommand::Edit {
        settings: changes.over(read),
        expected: read,
        host,
        confirm,
        dry_run,
    }
}

/// Run one `hosts` subcommand.
pub async fn run(command: HostCommandLine, context: Context) -> Outcome {
    let control_plane = ControlPlane::new(REQUEST_TIMEOUT, context.env)?;
    let outcome = match command {
        HostCommandLine::List => hosts(&control_plane, HostCommand::List {}).await?,
        HostCommandLine::Show { host } => HostOutcome::Host {
            host: find(&control_plane, host.as_str()).await?,
        },
        HostCommandLine::Register {
            name,
            endpoint,
            certificate,
            yes,
        } => {
            confirm::confirmed(
                context.env,
                yes,
                &format!(
                    "Register this host at {}",
                    endpoint.origin().ascii_serialization()
                ),
                name.as_str(),
            )?;
            let server_certificate_pem =
                std::fs::read_to_string(certificate).map_err(Failure::failed)?;
            hosts(
                &control_plane,
                HostCommand::Register {
                    name: name.to_string(),
                    endpoint: endpoint.to_string(),
                    server_certificate_pem,
                },
            )
            .await?
        }
        HostCommandLine::Edit {
            host,
            changes,
            dry_run,
            yes,
        } => {
            if !dry_run {
                confirm::require_terminal(yes)?;
            }
            let read = find(&control_plane, host.as_str()).await?.settings;
            let wanted = changes.over(read);
            if wanted == read {
                return Err(Failure::new(
                    Exit::Invalid,
                    rootcause::report!("host {host}: nothing to change"),
                ));
            }
            let confirm = if dry_run {
                host.to_string()
            } else {
                confirm::confirmed(
                    context.env,
                    yes,
                    &format!("Change host {host}: {}", difference(&read, &wanted)),
                    host.as_str(),
                )?
            };
            hosts(
                &control_plane,
                edit(host.to_string(), read, &changes, confirm, dry_run),
            )
            .await?
        }
    };
    context.print(&outcome, human)
}

async fn hosts(control_plane: &ControlPlane, command: HostCommand) -> Result<HostOutcome, Failure> {
    match control_plane.run(&AdminCommand::Hosts(command)).await? {
        AdminOutcome::Hosts(outcome) => Ok(outcome),
        other => Err(Failure::failed(format!(
            "the harness answered another area's outcome: {other:?}"
        ))),
    }
}

/// The host named `name`, as listed.
async fn find(control_plane: &ControlPlane, name: &str) -> Result<HostState, Failure> {
    let HostOutcome::Hosts { hosts } = hosts(control_plane, HostCommand::List {}).await? else {
        return Err(Failure::failed(
            "the harness answered another command's outcome",
        ));
    };
    hosts
        .into_iter()
        .find(|state| state.name == name)
        .ok_or_else(|| Failure::new(Exit::NotFound, rootcause::report!("no host {name}")))
}

/// The settings that differ, as `name old -> new`.
fn difference(read: &HostSettings, wanted: &HostSettings) -> String {
    let (Ok(serde_json::Value::Object(read)), Ok(serde_json::Value::Object(wanted))) =
        (serde_json::to_value(read), serde_json::to_value(wanted))
    else {
        return String::new();
    };
    wanted
        .iter()
        .filter(|(name, value)| read.get(*name) != Some(*value))
        .map(|(name, value)| {
            let before = read.get(name).map(ToString::to_string).unwrap_or_default();
            format!("{name} {before} -> {value}")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// An outcome as people read it.
fn human(outcome: &HostOutcome) -> String {
    match outcome {
        HostOutcome::Hosts { hosts } => hosts_table(hosts),
        HostOutcome::Host { host } => format!(
            "{}\n{}",
            hosts_table(std::slice::from_ref(host)),
            settings_lines(&host.settings)
        ),
        HostOutcome::WouldEdit { host } => format!(
            "dry run: nothing changed; the host would be\n{}\n{}",
            hosts_table(std::slice::from_ref(host)),
            settings_lines(&host.settings)
        ),
    }
}

/// Hosts as a table.
pub fn hosts_table(hosts: &[HostState]) -> String {
    table::render(
        &[
            "NAME",
            "ID",
            "ADMITTING",
            "VCPUS",
            "MEMORY_MIB",
            "RESIDENT_MIB",
            "REPORTED",
            "AWAKE",
            "SOLD",
            "COMPUTERS",
        ],
        &hosts
            .iter()
            .map(|host| {
                vec![
                    host.name.clone(),
                    host.id.to_string(),
                    host.settings.admitting.to_string(),
                    table::or_dash(host.total_vcpus),
                    table::or_dash(host.total_memory_mib),
                    table::or_dash(host.resident_memory_mib),
                    table::or_dash(host.memory_reported_at),
                    host.awake_capacity_units.to_string(),
                    host.sold_capacity_units.to_string(),
                    host.computers.to_string(),
                ]
            })
            .collect::<Vec<_>>(),
    )
}

fn settings_lines(settings: &HostSettings) -> String {
    let Ok(serde_json::Value::Object(fields)) = serde_json::to_value(settings) else {
        return String::new();
    };
    table::render(
        &["SETTING", "VALUE"],
        &fields
            .iter()
            .map(|(name, value)| vec![name.clone(), value.to_string()])
            .collect::<Vec<_>>(),
    )
}
