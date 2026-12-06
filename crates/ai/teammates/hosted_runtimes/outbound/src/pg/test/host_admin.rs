//! The operator's host rows: registration, the guarded settings write and
//! the list.

use hosted_runtimes_core::host_admin::{HostSettings, NewHost};
use hosted_runtimes_core::models::HostName;
use hosted_runtimes_core::ports::{HostAdminRepo, HostSettingsWrite};

use super::*;

fn new_host(name: &str) -> NewHost {
    NewHost {
        name: HostName::try_new(name).unwrap(),
        endpoint: "https://10.0.0.7:8444".parse().unwrap(),
        server_certificate_pem: "-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n"
            .to_owned(),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_registered_host_is_closed_with_the_column_defaults(pool: PgPool) {
    let repo = PgComputerRepo::new(pool);

    let host = repo
        .insert_host(&new_host("fc-host-1"))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(host.name, "fc-host-1");
    assert_eq!(host.endpoint.as_deref(), Some("https://10.0.0.7:8444/"));
    assert_eq!(
        host.settings,
        HostSettings {
            admitting: false,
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
    );
    assert_eq!(host.total_vcpus, None);
    assert_eq!(host.computers, 0);
    assert_eq!(
        repo.insert_host(&new_host("fc-host-1")).await.unwrap(),
        None
    );
    assert_eq!(repo.host_states().await.unwrap(), vec![host]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn settings_are_written_only_from_the_ones_read(pool: PgPool) {
    let repo = PgComputerRepo::new(pool);
    let read = repo
        .insert_host(&new_host("fc-host-1"))
        .await
        .unwrap()
        .unwrap()
        .settings;
    let name = HostName::try_new("fc-host-1").unwrap();
    let opened = HostSettings {
        admitting: true,
        max_concurrent_starts: 8,
        ..read
    };

    let written = repo.set_host_settings(&name, &read, &opened).await.unwrap();
    let stale = repo
        .set_host_settings(
            &name,
            &read,
            &HostSettings {
                ram_allocation_percent: 500,
                ..read
            },
        )
        .await
        .unwrap();
    let missing = repo
        .set_host_settings(&HostName::try_new("fc-host-2").unwrap(), &read, &opened)
        .await
        .unwrap();

    let HostSettingsWrite::Written(state) = written else {
        panic!("not written: {written:?}");
    };
    assert_eq!(state.settings, opened);
    assert_eq!(stale, HostSettingsWrite::Changed(opened));
    assert_eq!(missing, HostSettingsWrite::NotFound);
    assert_eq!(repo.host_states().await.unwrap()[0].settings, opened);
}
