use clap::Parser;

use super::*;

/// `hosts` alone, as the root parses it.
#[derive(Debug, clap::Parser)]
struct Root {
    #[command(subcommand)]
    hosts: HostCommandLine,
}

fn parse(line: &[&str]) -> HostCommandLine {
    Root::try_parse_from(std::iter::once("hosts").chain(line.iter().copied()))
        .unwrap()
        .hosts
}

fn read() -> HostSettings {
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
    }
}

#[test]
fn edit_changes_only_the_flags_given_over_what_was_read() {
    let HostCommandLine::Edit {
        host,
        changes,
        dry_run,
        yes,
    } = parse(&[
        "edit",
        "fc-host-1",
        "--admitting",
        "true",
        "--max-concurrent-starts",
        "8",
        "--yes",
    ])
    else {
        panic!("not edit");
    };
    assert!(yes && !dry_run);

    assert_eq!(
        edit(
            host.to_string(),
            read(),
            &changes,
            "fc-host-1".to_owned(),
            false
        ),
        HostCommand::Edit {
            host: "fc-host-1".to_owned(),
            expected: read(),
            settings: HostSettings {
                admitting: true,
                max_concurrent_starts: 8,
                ..read()
            },
            confirm: "fc-host-1".to_owned(),
            dry_run: false,
        }
    );
}

#[test]
fn the_confirmation_names_only_what_changes() {
    let wanted = HostSettings {
        ram_allocation_percent: 500,
        ..read()
    };

    assert_eq!(
        difference(&read(), &wanted),
        "ramAllocationPercent 400 -> 500"
    );
}

#[test]
fn register_reads_the_endpoint_and_certificate_file() {
    let HostCommandLine::Register {
        name,
        endpoint,
        certificate,
        yes,
    } = parse(&[
        "register",
        "firecracker-prod-1",
        "--endpoint",
        "https://10.0.0.7:8444",
        "--certificate",
        "server.crt",
    ])
    else {
        panic!("not register");
    };
    assert_eq!(name.as_str(), "firecracker-prod-1");
    assert!(!yes);
    assert_eq!(endpoint.as_str(), "https://10.0.0.7:8444/");
    assert_eq!(certificate, PathBuf::from("server.crt"));
}
