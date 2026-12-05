//! `teammates_admin hosts`: the Firecracker hosts, as the control plane's
//! `hosts` commands (`POST /internal/admin`): list them, register one (not
//! admitting), and edit a host's admission and overcommit settings. An edit
//! reads the host first and changes only the flags given; the harness
//! refuses it if the host changed since.

use std::path::PathBuf;
use std::time::Duration;

use hosted_runtimes::domain::host_admin::{HostCommand, HostOutcome, HostSettings, HostState};
use teammates_control::domain::{AdminCommand, AdminOutcome};

use crate::confirm;
use crate::control_plane::ControlPlane;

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
        name: String,
        /// Its agent's base URL, `https://<externalAddress>:8444`.
        #[arg(long)]
        endpoint: String,
        /// Its agent's `server.crt` (PEM).
        #[arg(long)]
        certificate: PathBuf,
    },
    /// Change a host's settings; the ones not given stay as read.
    Edit {
        /// The host's name.
        host: String,
        #[command(flatten)]
        changes: SettingsChanges,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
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
) -> HostCommand {
    HostCommand::Edit {
        settings: changes.over(read),
        expected: read,
        host,
        confirm,
    }
}

/// Run one `hosts` subcommand.
pub async fn run(command: HostCommandLine) -> Result<(), rootcause::Report> {
    let control_plane = ControlPlane::new(REQUEST_TIMEOUT)?;
    match command {
        HostCommandLine::List => {
            for host in list(&control_plane).await? {
                print_host(&host);
            }
        }
        HostCommandLine::Register {
            name,
            endpoint,
            certificate,
        } => {
            let server_certificate_pem = std::fs::read_to_string(certificate)?;
            print_host(
                &one(
                    &control_plane,
                    HostCommand::Register {
                        name,
                        endpoint,
                        server_certificate_pem,
                    },
                )
                .await?,
            );
        }
        HostCommandLine::Edit { host, changes, yes } => {
            let read = list(&control_plane)
                .await?
                .into_iter()
                .find(|state| state.name == host)
                .ok_or_else(|| rootcause::report!("no host {host}"))?
                .settings;
            let wanted = changes.over(read);
            if wanted == read {
                println!("host {host}: nothing to change");
                return Ok(());
            }
            let confirm = if yes {
                host.clone()
            } else {
                confirm::answer(
                    &format!("Change host {host}: {}", difference(&read, &wanted)),
                    &host,
                )?
            };
            print_host(&one(&control_plane, edit(host, read, &changes, confirm)).await?);
        }
    }
    Ok(())
}

async fn hosts(
    control_plane: &ControlPlane,
    command: HostCommand,
) -> Result<HostOutcome, rootcause::Report> {
    match control_plane.run(&AdminCommand::Hosts(command)).await? {
        AdminOutcome::Hosts(outcome) => Ok(outcome),
        other => Err(rootcause::report!(
            "the harness answered another area's outcome: {other:?}"
        )),
    }
}

async fn list(control_plane: &ControlPlane) -> Result<Vec<HostState>, rootcause::Report> {
    match hosts(control_plane, HostCommand::List {}).await? {
        HostOutcome::Hosts { hosts } => Ok(hosts),
        other => Err(rootcause::report!(
            "the harness answered another command's outcome: {other:?}"
        )),
    }
}

async fn one(
    control_plane: &ControlPlane,
    command: HostCommand,
) -> Result<HostState, rootcause::Report> {
    match hosts(control_plane, command).await? {
        HostOutcome::Host { host } => Ok(host),
        other => Err(rootcause::report!(
            "the harness answered another command's outcome: {other:?}"
        )),
    }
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

fn print_host(host: &HostState) {
    let admitting = if host.settings.admitting {
        "admitting"
    } else {
        "not admitting"
    };
    let hardware = match (host.total_vcpus, host.total_memory_mib) {
        (Some(vcpus), Some(memory)) => format!("{vcpus} vCPUs, {memory} MiB"),
        _ => "hardware not reported".to_owned(),
    };
    let memory = match (host.resident_memory_mib, host.memory_reported_at) {
        (Some(resident), Some(at)) => format!("resident {resident} MiB at {at}"),
        _ => "no memory report".to_owned(),
    };
    println!(
        "{} {} ({admitting}): {hardware}; {memory}; units awake {} sold {}; {} computers",
        host.name, host.id, host.awake_capacity_units, host.sold_capacity_units, host.computers
    );
    if let Ok(settings) = serde_json::to_string(&host.settings) {
        println!("  {settings}");
    }
}
