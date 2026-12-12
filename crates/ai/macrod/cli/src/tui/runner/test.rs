use harness_id::HarnessId;

use super::*;
use crate::config::HarnessCredentials;

#[test]
fn working_state_requires_valid_embedded_credentials() {
    let mut config: Config =
        toml::from_str(include_str!("../../../../config.example.toml")).expect("example config");
    assert!(!config_is_working(&config));

    config.credentials = Some(HarnessCredentials {
        harness_id: HarnessId::TEST_A,
        token: "invalid".to_owned(),
        pairing_id: None,
    });
    assert!(!config_is_working(&config));

    config.credentials.as_mut().unwrap().token = "mhns_secret".to_owned();
    assert!(config_is_working(&config));
}

#[test]
fn panel_startup_is_deferred_until_a_paired_daemon_can_export() {
    use crate::telemetry::operational::OperationalLogs;

    let mut startup = Some((false, None));
    record_startup(&OperationalLogs::default(), false, &mut startup);
    assert!(startup.is_some());

    let (logs, mut next) = OperationalLogs::capture();
    record_startup(&logs, false, &mut startup);
    assert!(startup.is_none());
    let record = next().unwrap();
    assert_eq!(record["kind"], "startup");
    assert_eq!(record["mode"], "panel");
    record_startup(&logs, false, &mut startup);
    assert!(next().is_none());
}
