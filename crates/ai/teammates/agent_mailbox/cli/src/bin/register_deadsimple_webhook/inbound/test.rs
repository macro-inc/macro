use clap::{CommandFactory, error::ErrorKind};

use super::*;

#[test]
fn command_is_valid() {
    Cli::command().debug_assert();
}

#[test]
fn parses_explicit_target_approval_and_json() {
    let cli = Cli::try_parse_from(["register", "--env", "prod", "--yes", "--json"]).unwrap();
    assert!(cli.env == TargetEnvironment::Prod);
    assert!(cli.yes);
    assert!(cli.json);

    let cli = Cli::try_parse_from(["register", "--environment", "dev"]).unwrap();
    assert!(cli.env == TargetEnvironment::Dev);
    assert!(!cli.yes);
    assert!(!cli.json);
}

#[test]
fn rejects_missing_invalid_and_conflicting_targets() {
    for (args, kind) in [
        (
            &["register", "--yes"][..],
            ErrorKind::MissingRequiredArgument,
        ),
        (
            &["register", "--env", "production"][..],
            ErrorKind::InvalidValue,
        ),
        (&["register", "--env", "local"][..], ErrorKind::InvalidValue),
        (
            &["register", "--env", "dev", "--environment", "prod"][..],
            ErrorKind::ArgumentConflict,
        ),
    ] {
        assert_eq!(Cli::try_parse_from(args).err().unwrap().kind(), kind);
    }
}

#[test]
fn ties_credential_config_and_webhook_to_each_selected_environment() {
    for (env, email, provider, config) in [
        (
            TargetEnvironment::Dev,
            EmailServiceUrl::DEV,
            DeadSimpleApiUrl::DEV,
            "dev",
        ),
        (
            TargetEnvironment::Prod,
            EmailServiceUrl::PROD,
            DeadSimpleApiUrl::PROD,
            "prd",
        ),
    ] {
        let target = Target::resolve(
            env,
            EmailServiceUrl::from_static(email),
            DeadSimpleApiUrl::from_static(provider),
        )
        .unwrap();
        assert_eq!(target.provider.as_str(), provider);
        assert_eq!(target.webhook, webhook_url(email));
        assert_eq!(target.doppler_config, config);
    }
}

#[test]
fn rejects_cross_environment_and_third_party_url_overrides() {
    for (env, wrong_email) in [
        (TargetEnvironment::Dev, EmailServiceUrl::prod()),
        (TargetEnvironment::Prod, EmailServiceUrl::dev()),
    ] {
        let provider = DeadSimpleApiUrl::default_for_environment(env.into());
        assert!(Target::resolve(env, wrong_email, provider).is_err());

        let email = EmailServiceUrl::default_for_environment(env.into());
        let wrong_provider = DeadSimpleApiUrl::from_static("https://example.com");
        assert!(Target::resolve(env, email, wrong_provider).is_err());
    }
}

#[test]
fn production_prompt_shows_the_target_and_requires_affirmative_input() {
    let cli = Cli::try_parse_from(["register", "--env", "prod"]).unwrap();
    let target =
        Target::resolve(cli.env, EmailServiceUrl::prod(), DeadSimpleApiUrl::prod()).unwrap();

    for (answer, accepted) in [
        ("yes\n", true),
        ("n\n", false),
        ("\n", false),
        ("", false),
        ("yes", false),
    ] {
        let mut diagnostic = Vec::new();
        assert_eq!(
            cli.confirm(&target, true, &mut answer.as_bytes(), &mut diagnostic)
                .unwrap(),
            accepted
        );

        let prompt = String::from_utf8(diagnostic).unwrap();
        assert!(prompt.contains("Register or reactivate"));
        assert!(prompt.contains("production"));
        assert!(prompt.contains(&target.webhook));
        assert!(prompt.contains(target.provider.as_str()));
    }
}

#[test]
fn non_tty_cannot_approve_production_through_stdin() {
    let cli = Cli::try_parse_from(["register", "--env", "prod"]).unwrap();
    let target =
        Target::resolve(cli.env, EmailServiceUrl::prod(), DeadSimpleApiUrl::prod()).unwrap();
    let mut input = &b"yes\n"[..];
    let mut diagnostic = Vec::new();

    assert!(
        !cli.confirm(&target, false, &mut input, &mut diagnostic)
            .unwrap()
    );
    assert_eq!(input, b"yes\n");
    assert!(diagnostic.is_empty());
}

#[test]
fn dev_and_explicit_approval_do_not_need_a_terminal() {
    for args in [
        &["register", "--env", "dev"][..],
        &["register", "--env", "prod", "--yes"][..],
    ] {
        let cli = Cli::try_parse_from(args).unwrap();
        let target = Target::resolve(
            cli.env,
            EmailServiceUrl::default_for_environment(cli.env.into()),
            DeadSimpleApiUrl::default_for_environment(cli.env.into()),
        )
        .unwrap();
        let mut diagnostic = Vec::new();
        assert!(
            cli.confirm(&target, false, &mut &b""[..], &mut diagnostic)
                .unwrap()
        );
        assert!(diagnostic.is_empty());
    }
}

#[test]
fn outcome_maps_to_distinct_exit_statuses() {
    assert_eq!(ExitCode::from(Outcome::Success), ExitCode::from(0));
    assert_eq!(ExitCode::from(Outcome::Failed), ExitCode::from(1));
    assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
}

#[test]
fn one_time_secret_only_goes_to_stdout_in_both_formats() {
    let target = Target::resolve(
        TargetEnvironment::Prod,
        EmailServiceUrl::prod(),
        DeadSimpleApiUrl::prod(),
    )
    .unwrap();
    let registration = Registration::Created {
        id: "wh-1".to_owned(),
        signing_secret: "fixture-signing-value".to_owned(),
    };

    for json in [false, true] {
        let mut output = Vec::new();
        let mut diagnostic = Vec::new();
        registration
            .render(json, &target, &mut output, &mut diagnostic)
            .unwrap();

        let output = String::from_utf8(output).unwrap();
        if json {
            assert_eq!(output.lines().count(), 1);
            assert!(output.ends_with('\n'));
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&output).unwrap(),
                serde_json::json!({
                    "webhook_id": "wh-1",
                    "url": target.webhook,
                    "status": "created",
                    "signing_secret": "fixture-signing-value",
                })
            );
        } else {
            assert_eq!(
                output,
                format!(
                    "registered wh-1 -> {}\nfixture-signing-value\n",
                    target.webhook
                )
            );
        }

        let diagnostic = String::from_utf8(diagnostic).unwrap();
        assert!(diagnostic.contains("email-service (prd)"));
        assert!(!diagnostic.contains("fixture-signing-value"));
    }
}

#[test]
fn existing_webhook_reports_reactivation_without_a_secret() {
    let target = Target::resolve(
        TargetEnvironment::Dev,
        EmailServiceUrl::dev(),
        DeadSimpleApiUrl::dev(),
    )
    .unwrap();
    let registration = Registration::Existing {
        id: "wh-1".to_owned(),
        ensured: EnsuredWebhook::TurnedBackOn,
    };
    let mut output = Vec::new();
    let mut diagnostic = Vec::new();
    registration
        .render(true, &target, &mut output, &mut diagnostic)
        .unwrap();

    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&output).unwrap(),
        serde_json::json!({
            "webhook_id": "wh-1",
            "url": target.webhook,
            "status": "turned_back_on",
        })
    );
    assert_eq!(diagnostic, b"Turned deliveries back on.\n");
}

#[test]
fn help_lists_the_target_and_approval_flags() {
    let help = Cli::try_parse_from(["register", "--help"]).err().unwrap();
    assert_eq!(help.kind(), ErrorKind::DisplayHelp);
    let message = help.to_string();
    assert!(message.contains("--env"));
    assert!(message.contains("--yes"));
}
