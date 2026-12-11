use super::*;

fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

#[test]
fn local_stacks_default_to_flagpig_and_run_dev_to_posthog() {
    assert_eq!(
        FlagsSource::resolve(Mode::Local, None).unwrap(),
        FlagsSource::Flagpig
    );
    assert_eq!(
        FlagsSource::resolve(Mode::Local, Some(FlagsSource::Posthog)).unwrap(),
        FlagsSource::Posthog
    );
    assert_eq!(
        FlagsSource::resolve(Mode::Dev, None).unwrap(),
        FlagsSource::Posthog
    );
    assert!(FlagsSource::resolve(Mode::Dev, Some(FlagsSource::Flagpig)).is_err());
}

#[test]
fn services_reach_flagpig_on_the_host_gateway_and_refresh_every_two_seconds() {
    let instance = Instance::derive(Some("agent-a"), Some(20_000)).unwrap();
    let flagpig = super::env(FlagsSource::Flagpig, &instance);
    assert_eq!(flagpig["FEATURE_FLAGS_SOURCE"], "flagpig");
    assert_eq!(
        flagpig["OVERRIDE_FLAG_PIG_URL"],
        format!(
            "http://host.docker.internal:{}",
            instance.port(Port::FlagPig)
        )
    );
    assert_eq!(flagpig["FEATURE_FLAGS_REFRESH_SECS"], "2");
    assert!(runs(Mode::Local, &flagpig));
    assert!(!runs(Mode::Dev, &flagpig));
    assert_eq!(
        frontend_env(FlagsSource::Flagpig),
        [("VITE_FEATURE_FLAGS_SOURCE", "flagpig")]
    );

    let posthog = super::env(FlagsSource::Posthog, &instance);
    assert_eq!(
        posthog,
        env(&[("FEATURE_FLAGS_SOURCE", "posthog")]),
        "no flagPig address and today's refresh intervals against real PostHog"
    );
    assert!(!runs(Mode::Local, &posthog));
}

#[test]
fn the_connector_rollout_flags_follow_the_connector_sidecar() {
    let instance = Instance::derive(Some("agent-a"), Some(20_000)).unwrap();
    let flags = "connect-v2,nango,composio".to_string();

    let with_connector = process_env(&instance, true);
    assert!(with_connector.contains(&("FLAGPIG_ON", flags.clone())));
    assert!(
        !with_connector
            .iter()
            .any(|(name, _)| *name == "FLAGPIG_OFF")
    );

    // Off on every start without it, even if an earlier run turned them on.
    let without = process_env(&instance, false);
    assert!(without.contains(&("FLAGPIG_OFF", flags)));
    assert!(!without.iter().any(|(name, _)| *name == "FLAGPIG_ON"));
}

#[test]
fn posthog_flags_on_a_local_stack_need_dopplers_key() {
    let stubs = env(&[("POSTHOG_API_KEY", "local-posthog-project-key")]);
    assert!(check_posthog_keys(Mode::Local, FlagsSource::Posthog, &stubs).is_err());
    assert!(check_posthog_keys(Mode::Local, FlagsSource::Flagpig, &stubs).is_ok());
    assert!(check_posthog_keys(Mode::Dev, FlagsSource::Posthog, &stubs).is_ok());
    let real = env(&[("POSTHOG_API_KEY", "phc_real")]);
    assert!(check_posthog_keys(Mode::Local, FlagsSource::Posthog, &real).is_ok());
}

#[test]
fn every_flags_line_names_flagpigs_dashboard_or_posthog() {
    let instance = Instance::derive(Some("agent-a"), Some(20_000)).unwrap();
    assert_eq!(
        summary_value(&instance, &super::env(FlagsSource::Flagpig, &instance)),
        dashboard_url(&instance)
    );
    // `--flags posthog` and `run_dev`, and an env from before flagPig.
    assert_eq!(
        summary_value(&instance, &super::env(FlagsSource::Posthog, &instance)),
        "PostHog"
    );
    assert_eq!(summary_value(&instance, &env(&[])), "PostHog");
}

#[test]
fn flagpig_runs_on_the_instance_port_and_is_proxied_per_instance() {
    let instance = Instance::derive(Some("agent-a"), Some(20_000)).unwrap();
    assert_eq!(
        dashboard_url(&instance),
        format!("{}/flagpig/", proxy::url(&instance))
    );
    assert!(state_path(&instance).ends_with("infra/local/generated/agent-a/flagpig.json"));
    assert!(log_path(&instance).ends_with("infra/local/generated/agent-a/run/flagpig.log"));
    let vars = process_env(&instance, false);
    assert!(vars.contains(&("PORT", instance.port(Port::FlagPig).to_string())));
    assert!(vars.contains(&("FLAGPIG_STATE", state_path(&instance).display().to_string())));
    assert!(
        vars.iter()
            .any(|(name, value)| *name == "FLAGPIG_DECLARED"
                && value.ends_with("/feature-flags.json"))
    );
    assert!(proxy_route().contains(
        "handle_path /flagpig/* {\n        reverse_proxy host.docker.internal:{$FLAGPIG_PORT}"
    ));
}

#[test]
fn the_instance_can_follow_the_verb() {
    let mut instance = super::super::cli::InstanceArgs::default();
    let args = ["set", "a", "on", "--instance", "agent-a"]
        .map(String::from)
        .to_vec();
    assert_eq!(
        take_instance_args(&mut instance, args).unwrap(),
        ["set", "a", "on"]
    );
    assert_eq!(instance.instance.as_deref(), Some("agent-a"));
    assert!(take_instance_args(&mut instance, vec!["--instance".into()]).is_err());
}

#[test]
fn stop_recorded_signals_only_a_running_flagpig() {
    let instance = Instance::derive(Some("flagpig-stop-test"), Some(21_000)).unwrap();
    let _ = std::fs::remove_dir_all(instance.artifact_dir());
    let pid_file = pid_path(&instance);
    std::fs::create_dir_all(pid_file.parent().unwrap()).unwrap();

    // No pid file: nothing to stop.
    stop_recorded(&instance);
    assert!(!pid_file.exists());

    // A stale pid file, whose process has exited: removed, nothing signalled.
    let mut exited = Command::new("true").spawn().unwrap();
    exited.wait().unwrap();
    std::fs::write(&pid_file, exited.id().to_string()).unwrap();
    stop_recorded(&instance);
    assert!(!pid_file.exists());

    // A reused pid, now running something other than flagPig: left running.
    let mut other = Command::new("sleep").arg("30").spawn().unwrap();
    std::fs::write(&pid_file, other.id().to_string()).unwrap();
    stop_recorded(&instance);
    assert!(!pid_file.exists());
    assert!(
        other.try_wait().unwrap().is_none(),
        "a process that isn't flagPig must survive"
    );

    other.kill().unwrap();
    other.wait().unwrap();
    let _ = std::fs::remove_dir_all(instance.artifact_dir());
}
