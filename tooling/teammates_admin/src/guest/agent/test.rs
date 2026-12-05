use std::collections::BTreeMap;
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use teammate_guest_protocol::command::{AgentCommand, AgentOutcome, AgentRefusal, Environment};

use super::{AgentConfig, AgentEnvironment, AgentUnit};

/// The agent's service as `remove` sees it: counts stops, and fails them
/// while `failing`.
#[derive(Clone, Default)]
pub(in crate::guest) struct FakeUnit {
    pub stops: Arc<AtomicU32>,
    pub failing: Arc<AtomicBool>,
}

impl AgentUnit for FakeUnit {
    fn stop(&self) -> bool {
        self.stops.fetch_add(1, Ordering::SeqCst);
        !self.failing.load(Ordering::SeqCst)
    }
}

/// The agent's files in `directory`, owned by whoever runs the test (root
/// can't be asked for): macro's on a computer.
pub(in crate::guest) fn agent_environment(directory: &Path, unit: FakeUnit) -> AgentEnvironment {
    let owner = std::fs::metadata(directory).unwrap();
    AgentEnvironment::new(
        AgentConfig {
            agent_unit: "macro-agent.service".to_owned(),
            environment: directory.join("agent.env"),
            browser_network: directory.join("browser-network.env"),
            user: owner.uid(),
            group: owner.gid(),
            setup_traceparent: directory.join("run/agent-traceparent"),
        },
        Box::new(unit),
    )
}

fn deliver(environment: &[(&str, &str)], browser_network: &[(&str, &str)]) -> AgentCommand {
    let pairs = |pairs: &[(&str, &str)]| {
        Environment(
            pairs
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect::<BTreeMap<_, _>>(),
        )
    };
    AgentCommand::Deliver {
        environment: pairs(environment),
        browser_network: pairs(browser_network),
    }
}

fn mode(path: &Path) -> u32 {
    std::fs::symlink_metadata(path)
        .unwrap()
        .permissions()
        .mode()
        & 0o7777
}

#[test]
fn deliver_installs_both_files_whole_private_and_escaped() {
    let directory = tempfile::tempdir().unwrap();
    let agent = agent_environment(directory.path(), FakeUnit::default());

    let outcome = agent.run(&deliver(
        &[
            ("MACRO_API_KEY", "mak_secret"),
            ("MACRO_AGENT_NAME", r#"Ada "the" \ agent"#),
        ],
        &[
            ("MACRO_BROWSER_NETWORK_KEY", "mbn_secret"),
            ("MACRO_API_KEY", "mak_secret"),
        ],
    ));

    assert_eq!(outcome, AgentOutcome::Delivered {});
    let agent_env = directory.path().join("agent.env");
    let browser_network = directory.path().join("browser-network.env");
    assert_eq!(
        std::fs::read_to_string(&agent_env).unwrap(),
        "MACRO_AGENT_NAME=\"Ada \\\"the\\\" \\\\ agent\"\nMACRO_API_KEY=\"mak_secret\"\n"
    );
    assert_eq!(
        std::fs::read_to_string(&browser_network).unwrap(),
        "MACRO_API_KEY=\"mak_secret\"\nMACRO_BROWSER_NETWORK_KEY=\"mbn_secret\"\n"
    );
    assert_eq!(mode(&agent_env), 0o600);
    assert_eq!(mode(&browser_network), 0o600);
    // No staged file is left beside them.
    let mut names: Vec<_> = std::fs::read_dir(directory.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["agent.env", "browser-network.env"]);
}

#[test]
fn an_unchanged_file_is_not_rewritten_and_a_changed_one_is() {
    let directory = tempfile::tempdir().unwrap();
    let agent = agent_environment(directory.path(), FakeUnit::default());
    let agent_env = directory.path().join("agent.env");
    let browser_network = directory.path().join("browser-network.env");
    let first = deliver(
        &[("MACRO_API_KEY", "mak_one")],
        &[("MACRO_BROWSER_NETWORK_KEY", "mbn_one")],
    );
    assert_eq!(agent.run(&first), AgentOutcome::Delivered {});
    let agent_inode = std::fs::metadata(&agent_env).unwrap().ino();

    // The same environment with a rotated browser network key: only the
    // browser network's file is replaced, so the agent isn't restarted.
    let browser_inode = std::fs::metadata(&browser_network).unwrap().ino();
    let rotated = deliver(
        &[("MACRO_API_KEY", "mak_one")],
        &[("MACRO_BROWSER_NETWORK_KEY", "mbn_two")],
    );
    assert_eq!(agent.run(&rotated), AgentOutcome::Delivered {});
    assert_eq!(std::fs::metadata(&agent_env).unwrap().ino(), agent_inode);
    assert_ne!(
        std::fs::metadata(&browser_network).unwrap().ino(),
        browser_inode
    );

    // A file whose mode drifted is written again.
    std::fs::set_permissions(&agent_env, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(agent.run(&rotated), AgentOutcome::Delivered {});
    assert_eq!(mode(&agent_env), 0o600);
    assert_ne!(std::fs::metadata(&agent_env).unwrap().ino(), agent_inode);
}

#[test]
fn deliver_without_a_browser_network_removes_its_file() {
    let directory = tempfile::tempdir().unwrap();
    let agent = agent_environment(directory.path(), FakeUnit::default());
    let browser_network = directory.path().join("browser-network.env");
    agent.run(&deliver(
        &[("MACRO_API_KEY", "mak_one")],
        &[("MACRO_BROWSER_NETWORK_KEY", "mbn_one")],
    ));
    assert!(browser_network.exists());

    let outcome = agent.run(&deliver(&[("MACRO_API_KEY", "mak_one")], &[]));

    assert_eq!(outcome, AgentOutcome::Delivered {});
    assert!(!browser_network.exists());
    assert!(directory.path().join("agent.env").exists());
}

#[test]
fn a_refused_environment_changes_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let agent = agent_environment(directory.path(), FakeUnit::default());
    let installed = deliver(
        &[("MACRO_API_KEY", "mak_one")],
        &[("MACRO_BROWSER_NETWORK_KEY", "mbn_one")],
    );
    agent.run(&installed);
    let agent_env = std::fs::read(directory.path().join("agent.env")).unwrap();
    let browser_network = std::fs::read(directory.path().join("browser-network.env")).unwrap();
    let large = "x".repeat(64 * 1024);

    for (command, reason) in [
        (deliver(&[], &[]), AgentRefusal::Malformed),
        (
            deliver(&[("lower_case", "value")], &[]),
            AgentRefusal::Malformed,
        ),
        (
            deliver(&[("MACRO_API_KEY", "one\nMACRO_OTHER=two")], &[]),
            AgentRefusal::Malformed,
        ),
        (
            deliver(
                &[("MACRO_API_KEY", "mak_one")],
                &[("MACRO_BROWSER_NETWORK_KEY", "mbn\rtwo")],
            ),
            AgentRefusal::Malformed,
        ),
        (
            deliver(
                &[
                    ("MACRO_API_KEY", "mak_one"),
                    ("MACRO_BROWSER_NETWORK_KEY", "mbn_one"),
                ],
                &[],
            ),
            AgentRefusal::BrowserNetworkKeyInEnvironment,
        ),
        (
            deliver(
                &[("MACRO_API_KEY", "mak_one")],
                &[("MACRO_API_KEY", "mak_one")],
            ),
            AgentRefusal::BrowserNetworkWithoutKey,
        ),
        (
            deliver(&[("MACRO_API_KEY", large.as_str())], &[]),
            AgentRefusal::TooLarge,
        ),
        (
            deliver(
                &[("MACRO_API_KEY", "mak_one")],
                &[("MACRO_BROWSER_NETWORK_KEY", large.as_str())],
            ),
            AgentRefusal::TooLarge,
        ),
    ] {
        assert_eq!(agent.run(&command), AgentOutcome::Refused { reason });
        assert_eq!(
            std::fs::read(directory.path().join("agent.env")).unwrap(),
            agent_env
        );
        assert_eq!(
            std::fs::read(directory.path().join("browser-network.env")).unwrap(),
            browser_network
        );
    }
}

#[test]
fn remove_deletes_both_files_and_stops_the_agent_and_is_safe_to_repeat() {
    let directory = tempfile::tempdir().unwrap();
    let unit = FakeUnit::default();
    let agent = agent_environment(directory.path(), unit.clone());
    agent.run(&deliver(
        &[("MACRO_API_KEY", "mak_one")],
        &[("MACRO_BROWSER_NETWORK_KEY", "mbn_one")],
    ));
    assert_eq!(unit.stops.load(Ordering::SeqCst), 0);

    assert_eq!(
        agent.run(&AgentCommand::Remove {}),
        AgentOutcome::Removed {}
    );
    assert!(!directory.path().join("agent.env").exists());
    assert!(!directory.path().join("browser-network.env").exists());
    assert_eq!(unit.stops.load(Ordering::SeqCst), 1);

    // Again, with nothing left: removed, and stopped again.
    assert_eq!(
        agent.run(&AgentCommand::Remove {}),
        AgentOutcome::Removed {}
    );
    assert_eq!(unit.stops.load(Ordering::SeqCst), 2);
}

#[test]
fn a_stop_that_fails_is_reported_and_a_retry_finishes() {
    let directory = tempfile::tempdir().unwrap();
    let unit = FakeUnit::default();
    let agent = agent_environment(directory.path(), unit.clone());
    agent.run(&deliver(&[("MACRO_API_KEY", "mak_one")], &[]));
    unit.failing.store(true, Ordering::SeqCst);

    assert_eq!(agent.run(&AgentCommand::Remove {}), AgentOutcome::Failed {});
    // The files went first, so nothing starts the agent again meanwhile.
    assert!(!directory.path().join("agent.env").exists());

    unit.failing.store(false, Ordering::SeqCst);
    assert_eq!(
        agent.run(&AgentCommand::Remove {}),
        AgentOutcome::Removed {}
    );
}

#[test]
fn a_file_that_cannot_be_written_fails_and_leaves_nothing_staged() {
    let directory = tempfile::tempdir().unwrap();
    let absent = directory.path().join("absent");
    let agent = AgentEnvironment::new(
        AgentConfig {
            agent_unit: "macro-agent.service".to_owned(),
            environment: absent.join("agent.env"),
            browser_network: absent.join("browser-network.env"),
            user: 0,
            group: 0,
            setup_traceparent: absent.join("agent-traceparent"),
        },
        Box::new(FakeUnit::default()),
    );
    let outcome = agent.run(&deliver(&[("MACRO_API_KEY", "mak_one")], &[]));
    assert_eq!(outcome, AgentOutcome::Failed {});
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
}

#[test]
fn the_first_setup_trace_of_a_boot_is_left_for_the_agent() {
    let directory = tempfile::tempdir().unwrap();
    let agent = agent_environment(directory.path(), FakeUnit::default());
    let trace = directory.path().join("run/agent-traceparent");

    // Not a traceparent: nothing is written.
    agent.record_setup_trace(Some("00-abc; rm -rf /"));
    agent.record_setup_trace(Some(
        "00-00000000000000000000000000000000-00f067aa0ba902b7-01",
    ));
    agent.record_setup_trace(None);
    assert!(!trace.exists());

    agent.record_setup_trace(Some(
        "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
    ));
    assert_eq!(
        std::fs::read_to_string(&trace).unwrap(),
        "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01\n"
    );
    assert_eq!(mode(&trace), 0o644);

    // A redelivery's fresh trace changes nothing, and leaves nothing staged.
    agent.record_setup_trace(Some(
        "00-11111111111111111111111111111111-2222222222222222-01",
    ));
    assert_eq!(
        std::fs::read_to_string(&trace).unwrap(),
        "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01\n"
    );
    assert_eq!(
        std::fs::read_dir(directory.path().join("run"))
            .unwrap()
            .count(),
        1
    );
}
