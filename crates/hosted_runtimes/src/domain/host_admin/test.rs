//! The hosts commands over in-memory host rows.

use std::sync::Mutex;

use chrono::{TimeZone, Utc};
use uuid::Uuid;

use super::*;

const PEM: &str = "-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----";

/// Host rows in memory, as the table keeps them.
#[derive(Default)]
struct FakeHosts {
    rows: Mutex<Vec<HostState>>,
}

#[derive(Debug, thiserror::Error)]
#[error("unused")]
struct Never;

impl HostAdminRepo for FakeHosts {
    type Err = Never;

    async fn host_states(&self) -> Result<Vec<HostState>, Never> {
        Ok(self.rows.lock().unwrap().clone())
    }

    async fn insert_host(&self, host: &NewHost) -> Result<Option<HostState>, Never> {
        let mut rows = self.rows.lock().unwrap();
        if rows.iter().any(|row| row.name == host.name.as_str()) {
            return Ok(None);
        }
        let state = HostState {
            id: HostId::new(Uuid::now_v7()),
            name: host.name.as_str().to_owned(),
            endpoint: Some(host.endpoint.to_string()),
            settings: HostSettings {
                admitting: false,
                ..defaults()
            },
            awake_capacity_units: 0,
            sold_capacity_units: 0,
            total_vcpus: None,
            total_memory_mib: None,
            resident_memory_mib: None,
            memory_reported_at: None,
            pool_used_bytes: None,
            pool_total_bytes: None,
            pool_measured_at: None,
            computers: 0,
            registered_at: Utc.timestamp_opt(1_800_000_000, 0).unwrap(),
        };
        rows.push(state.clone());
        Ok(Some(state))
    }

    async fn set_host_settings(
        &self,
        host: &HostName,
        expected: &HostSettings,
        settings: &HostSettings,
    ) -> Result<HostSettingsWrite, Never> {
        let mut rows = self.rows.lock().unwrap();
        let Some(row) = rows.iter_mut().find(|row| row.name == host.as_str()) else {
            return Ok(HostSettingsWrite::NotFound);
        };
        if row.settings != *expected {
            return Ok(HostSettingsWrite::Changed(row.settings));
        }
        row.settings = *settings;
        Ok(HostSettingsWrite::Written(Box::new(row.clone())))
    }
}

/// The table's column defaults, admitting.
fn defaults() -> HostSettings {
    HostSettings {
        admitting: true,
        max_concurrent_starts: 1,
        cpu_allocation_percent: 600,
        ram_allocation_percent: 400,
        reserved_vcpus: 2,
        reserved_memory_gib: 16,
        oversell_factor: 2,
        memory_low_watermark_percent: 70,
        memory_high_watermark_percent: 80,
        memory_hard_ceiling_percent: 90,
        start_resident_memory_mib: 1536,
        minimum_idle_seconds: 900,
        memory_report_freshness_seconds: 30,
        pool_ceiling_percent: 85,
    }
}

fn register(name: &str) -> HostCommand {
    HostCommand::Register {
        name: name.to_owned(),
        endpoint: "https://10.0.0.7:8444".to_owned(),
        server_certificate_pem: PEM.to_owned(),
    }
}

fn edit(expected: HostSettings, settings: HostSettings) -> HostCommand {
    HostCommand::Edit {
        host: "fc-host-1".to_owned(),
        expected,
        settings,
        confirm: "fc-host-1".to_owned(),
        dry_run: false,
    }
}

async fn registered() -> HostAdmin<FakeHosts> {
    let admin = HostAdmin::new(FakeHosts::default());
    admin.run(register("fc-host-1")).await.unwrap();
    admin
}

#[tokio::test]
async fn a_registered_host_is_listed_not_admitting() {
    let admin = registered().await;

    let HostOutcome::Hosts { hosts } = admin.run(HostCommand::List {}).await.unwrap() else {
        panic!("not a list");
    };

    assert_eq!(hosts.len(), 1);
    assert_eq!(hosts[0].name, "fc-host-1");
    assert_eq!(hosts[0].endpoint.as_deref(), Some("https://10.0.0.7:8444/"));
    assert!(!hosts[0].settings.admitting);
}

#[tokio::test]
async fn registering_a_taken_name_is_refused() {
    let admin = registered().await;

    let error = admin.run(register("fc-host-1")).await.unwrap_err();

    assert!(matches!(error, HostAdminError::Exists(name) if name == "fc-host-1"));
}

#[tokio::test]
async fn registration_needs_a_host_name_an_https_endpoint_and_one_certificate() {
    let admin = HostAdmin::new(FakeHosts::default());

    let bad_name = admin.run(register("fc host")).await.unwrap_err();
    let plain_http = admin
        .run(HostCommand::Register {
            name: "fc-host-1".to_owned(),
            endpoint: "http://10.0.0.7:8444".to_owned(),
            server_certificate_pem: PEM.to_owned(),
        })
        .await
        .unwrap_err();
    let two = admin
        .run(HostCommand::Register {
            name: "fc-host-1".to_owned(),
            endpoint: "https://10.0.0.7:8444".to_owned(),
            server_certificate_pem: format!("{PEM}\n{PEM}"),
        })
        .await
        .unwrap_err();

    assert!(matches!(bad_name, HostAdminError::Name(_)));
    assert!(matches!(plain_http, HostAdminError::Endpoint));
    assert!(matches!(two, HostAdminError::Certificate));
    assert!(admin.repo.rows.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_edit_from_the_settings_read_is_written() {
    let admin = registered().await;
    let read = HostSettings {
        admitting: false,
        ..defaults()
    };
    let wanted = HostSettings {
        ram_allocation_percent: 500,
        ..defaults()
    };

    let HostOutcome::Host { host } = admin.run(edit(read, wanted)).await.unwrap() else {
        panic!("not a host");
    };

    assert_eq!(host.settings, wanted);
}

#[tokio::test]
async fn an_edit_from_stale_settings_changes_nothing_and_says_what_they_are() {
    let admin = registered().await;
    let stale = defaults();

    let error = admin
        .run(edit(
            stale,
            HostSettings {
                admitting: false,
                ..defaults()
            },
        ))
        .await
        .unwrap_err();

    let HostAdminError::Changed { current, .. } = error else {
        panic!("not a conflict: {error}");
    };
    assert!(!current.admitting);
    assert_eq!(*current, admin.repo.rows.lock().unwrap()[0].settings);
}

#[tokio::test]
async fn an_edit_must_be_confirmed_with_the_host_name() {
    let admin = registered().await;

    let error = admin
        .run(HostCommand::Edit {
            host: "fc-host-1".to_owned(),
            expected: defaults(),
            settings: defaults(),
            confirm: "fc-host-2".to_owned(),
            dry_run: false,
        })
        .await
        .unwrap_err();

    assert!(matches!(error, HostAdminError::Unconfirmed(_)));
}

#[tokio::test]
async fn incoherent_settings_are_refused_before_storage() {
    let admin = registered().await;
    let read = HostSettings {
        admitting: false,
        ..defaults()
    };

    let watermarks = admin
        .run(edit(
            read,
            HostSettings {
                memory_low_watermark_percent: 85,
                ..read
            },
        ))
        .await
        .unwrap_err();
    let no_starts = admin
        .run(edit(
            read,
            HostSettings {
                max_concurrent_starts: 0,
                ..read
            },
        ))
        .await
        .unwrap_err();
    let too_large = admin
        .run(edit(
            read,
            HostSettings {
                reserved_vcpus: u32::MAX,
                ..read
            },
        ))
        .await
        .unwrap_err();
    let pool_ceiling = admin
        .run(edit(
            read,
            HostSettings {
                pool_ceiling_percent: 101,
                ..read
            },
        ))
        .await
        .unwrap_err();

    assert!(matches!(
        pool_ceiling,
        HostAdminError::Settings(InvalidHostSettings::Overcommit(
            InvalidOvercommitPolicy::PoolCeilingRange
        ))
    ));
    assert!(matches!(
        watermarks,
        HostAdminError::Settings(InvalidHostSettings::Overcommit(
            InvalidOvercommitPolicy::WatermarkOrder
        ))
    ));
    assert!(matches!(
        no_starts,
        HostAdminError::Settings(InvalidHostSettings::NoStarts)
    ));
    assert!(matches!(
        too_large,
        HostAdminError::Settings(InvalidHostSettings::TooLarge("reservedVcpus"))
    ));
    assert_eq!(admin.repo.rows.lock().unwrap()[0].settings, read);
}

#[tokio::test]
async fn editing_an_unknown_host_is_not_found() {
    let admin = HostAdmin::new(FakeHosts::default());

    let error = admin.run(edit(defaults(), defaults())).await.unwrap_err();

    assert!(matches!(error, HostAdminError::NotFound(_)));
}

#[tokio::test]
async fn a_dry_run_edit_answers_the_host_as_it_would_be_and_writes_nothing() {
    let admin = registered().await;
    let read = HostSettings {
        admitting: false,
        ..defaults()
    };
    let wanted = HostSettings {
        admitting: true,
        ..read
    };

    let outcome = admin
        .run(HostCommand::Edit {
            host: "fc-host-1".to_owned(),
            expected: read,
            settings: wanted,
            confirm: "fc-host-1".to_owned(),
            dry_run: true,
        })
        .await
        .unwrap();

    let HostOutcome::WouldEdit { host } = outcome else {
        panic!("not a plan: {outcome:?}");
    };
    assert_eq!(host.settings, wanted);
    assert_eq!(admin.repo.rows.lock().unwrap()[0].settings, read);
}
