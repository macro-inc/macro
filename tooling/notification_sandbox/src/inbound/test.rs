use std::{io::Cursor, num::NonZeroUsize, time::Duration};

use clap::{CommandFactory as _, Parser as _, error::ErrorKind};
use macro_user_id::user_id::MacroUserIdStr;
use notification_core::models::email_notification_digest::{
    StateMachineDecisionC,
    ports::{ClaimResult, MessageId},
};
use rootcause::Report;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::{
    cli::{Cli, SnsModeArg},
    confirm::confirm_real_sns,
    session::{
        SessionChannels, drain_egress_log, render_digest_poll, render_reconcile_decision,
        render_send_outcome, run_session, write_error, write_refusal,
    },
    wizard::{ConfigResolutionError, resolve_sandbox_config},
};
use crate::core::{
    config::{DEFAULT_FROM_EMAIL, RealSnsConfirmationTarget, SandboxSnsConfig},
    ports::{SandboxBackend, SendNotificationOutcome},
    target::{SigningSecret, SnsEndpointArn, TargetRefusal},
};

const VALID_ARN_1: &str = "arn:aws:sns:us-east-1:123456789012:endpoint/APNS/macro-app/11111111-1111-1111-1111-111111111111";
const VALID_ARN_2: &str = "arn:aws:sns:us-east-1:123456789012:endpoint/APNS/macro-app/22222222-2222-2222-2222-222222222222";

#[test]
fn clap_command_debug_assert_passes() {
    Cli::command().debug_assert();
}

#[test]
fn parses_valid_cli_combinations() {
    let minimal = Cli::try_parse_from(["notification_sandbox"]).expect("minimal args");
    assert_eq!(minimal.from_email.as_str(), DEFAULT_FROM_EMAIL);
    assert!(minimal.database_url.is_none());
    assert!(minimal.redis_uri.is_none());
    assert!(minimal.sns_mode.is_none());
    assert!(!minimal.yes);

    let full_mock = Cli::try_parse_from([
        "notification_sandbox",
        "--database-url",
        "postgres://user:pass@127.0.0.1:5432/macrodb",
        "--redis-uri",
        "redis://127.0.0.1:6379/1",
        "--recipient-email",
        "alice@example.com",
        "--from-email",
        "sender@example.com",
        "--digest-window-minutes",
        "15",
        "--online-threshold-minutes",
        "10",
        "--blocked",
        "--sns-mode",
        "mock",
        "--num-endpoints",
        "3",
    ])
    .expect("full mock args");
    assert_eq!(
        full_mock.recipient_email.as_ref().map(|u| u.email_str()),
        Some("alice@example.com")
    );
    assert_eq!(full_mock.from_email.as_str(), "sender@example.com");
    assert_eq!(full_mock.digest_window_minutes, Some(15));
    assert_eq!(full_mock.online_threshold_minutes, Some(10));
    assert_eq!(full_mock.blocked, Some(true));
    assert_eq!(full_mock.sns_mode, Some(SnsModeArg::Mock));
    assert_eq!(full_mock.num_endpoints, NonZeroUsize::new(3));
    assert!(full_mock.validate_flags().is_ok());

    let explicit_unblocked = Cli::try_parse_from(["notification_sandbox", "--blocked=false"])
        .expect("explicit --blocked=false");
    assert_eq!(explicit_unblocked.blocked, Some(false));

    let real_sns = Cli::try_parse_from([
        "notification_sandbox",
        "--sns-mode",
        "real",
        "--endpoint-arn",
        VALID_ARN_1,
        "--endpoint-arn",
        VALID_ARN_2,
        "--num-endpoints",
        "2",
        "--yes",
    ])
    .expect("real sns args");
    assert_eq!(real_sns.sns_mode, Some(SnsModeArg::Real));
    assert_eq!(real_sns.endpoint_arn.len(), 2);
    assert!(real_sns.yes);
    assert!(real_sns.validate_flags().is_ok());
}

#[test]
fn rejects_invalid_cli_flags_and_values() {
    let unknown_env = Cli::try_parse_from(["notification_sandbox", "--env", "prod"])
        .expect_err("must reject --env");
    assert_eq!(unknown_env.kind(), ErrorKind::UnknownArgument);

    let zero_endpoints = Cli::try_parse_from(["notification_sandbox", "--num-endpoints", "0"])
        .expect_err("must reject zero endpoints");
    assert_eq!(zero_endpoints.kind(), ErrorKind::ValueValidation);

    let bad_email = Cli::try_parse_from(["notification_sandbox", "--recipient-email", "not-email"])
        .expect_err("must reject invalid recipient email");
    assert_eq!(bad_email.kind(), ErrorKind::ValueValidation);

    let bad_from = Cli::try_parse_from(["notification_sandbox", "--from-email", "not-email"])
        .expect_err("must reject invalid from email");
    assert_eq!(bad_from.kind(), ErrorKind::ValueValidation);

    let bad_arn = Cli::try_parse_from(["notification_sandbox", "--endpoint-arn", "arn:aws:s3:::x"])
        .expect_err("must reject invalid endpoint arn");
    assert_eq!(bad_arn.kind(), ErrorKind::ValueValidation);

    let bad_mode = Cli::try_parse_from(["notification_sandbox", "--sns-mode", "aws"])
        .expect_err("must reject unknown sns mode");
    assert_eq!(bad_mode.kind(), ErrorKind::InvalidValue);

    let mock_with_arn = Cli::try_parse_from([
        "notification_sandbox",
        "--sns-mode",
        "mock",
        "--endpoint-arn",
        VALID_ARN_1,
    ])
    .expect("parses before cross-flag validation");
    assert_eq!(
        mock_with_arn.validate_flags(),
        Err(TargetRefusal::EndpointArnWithMockSns)
    );
}

#[test]
fn confirm_real_sns_gate_enforces_interactive_approval_or_yes() {
    let target = RealSnsConfirmationTarget {
        recipient: Some(MacroUserIdStr::try_from_email("alice@example.com").expect("valid")),
        endpoint_arns: vec![SnsEndpointArn::parse(VALID_ARN_1).expect("valid arn")],
    };

    // --yes bypasses prompt without touching stdin or stderr.
    let mut diag = Vec::new();
    assert!(confirm_real_sns(true, false, Cursor::new(""), &mut diag, &target).is_ok());
    assert!(diag.is_empty());

    // Non-TTY without --yes fails closed and prints target details on stderr.
    let mut diag = Vec::new();
    let err = confirm_real_sns(false, false, Cursor::new("yes\n"), &mut diag, &target)
        .expect_err("non-tty must refuse");
    assert_eq!(err, TargetRefusal::RealSnsNotConfirmed);
    let stderr = String::from_utf8(diag).expect("utf8");
    assert!(stderr.contains(VALID_ARN_1));
    assert!(stderr.contains("alice@example.com"));

    // Interactive EOF fails closed.
    let mut diag = Vec::new();
    assert_eq!(
        confirm_real_sns(false, true, Cursor::new(""), &mut diag, &target),
        Err(TargetRefusal::RealSnsNotConfirmed)
    );

    // Interactive refusal fails closed.
    let mut diag = Vec::new();
    assert_eq!(
        confirm_real_sns(false, true, Cursor::new("no\n"), &mut diag, &target),
        Err(TargetRefusal::RealSnsNotConfirmed)
    );

    // Interactive "y" and "yes" succeed.
    for reply in ["y\n", "yes\n", "YES\r\n"] {
        let mut diag = Vec::new();
        assert!(confirm_real_sns(false, true, Cursor::new(reply), &mut diag, &target).is_ok());
        let stderr = String::from_utf8(diag).expect("utf8");
        assert!(stderr.contains(VALID_ARN_1));
        assert!(stderr.contains("alice@example.com"));
    }
}

#[test]
fn non_tty_config_resolution_refuses_unconfirmed_real_sns_and_fails_cleanly_on_missing_inputs() {
    // Missing flags on non-TTY fails cleanly without panic.
    let minimal = Cli::try_parse_from(["notification_sandbox"]).expect("minimal");
    let mut diag = Vec::new();
    let err = resolve_sandbox_config(
        &minimal,
        None,
        None,
        SigningSecret::from_optional_env(None),
        false,
        Cursor::new(""),
        &mut diag,
    )
    .expect_err("non-tty missing flags must fail");
    assert!(matches!(err, ConfigResolutionError::Operational(_)));

    // Real SNS without --yes on non-TTY refuses with exit 3 even before optional flags.
    let real_unconfirmed = Cli::try_parse_from([
        "notification_sandbox",
        "--sns-mode",
        "real",
        "--endpoint-arn",
        VALID_ARN_1,
    ])
    .expect("real unconfirmed");
    let mut diag = Vec::new();
    let err = resolve_sandbox_config(
        &real_unconfirmed,
        None,
        None,
        SigningSecret::from_optional_env(None),
        false,
        Cursor::new(""),
        &mut diag,
    )
    .expect_err("real sns without --yes must refuse");
    assert!(matches!(
        err,
        ConfigResolutionError::Refused(TargetRefusal::RealSnsNotConfirmed)
    ));
    assert!(String::from_utf8(diag).expect("utf8").contains(VALID_ARN_1));

    // Fully specified real SNS with --yes resolves cleanly on non-TTY.
    let real_confirmed = Cli::try_parse_from([
        "notification_sandbox",
        "--sns-mode",
        "real",
        "--endpoint-arn",
        VALID_ARN_1,
        "--recipient-email",
        "alice@example.com",
        "--yes",
    ])
    .expect("real confirmed");
    let mut diag = Vec::new();
    let resolved = resolve_sandbox_config(
        &real_confirmed,
        None,
        None,
        SigningSecret::from_optional_env(Some("secret")),
        false,
        Cursor::new(""),
        &mut diag,
    )
    .expect("should resolve");
    assert_eq!(resolved.digest_window, Duration::from_secs(30 * 60));
    assert_eq!(resolved.online_threshold, Duration::from_secs(5 * 60));
    assert_eq!(resolved.num_endpoints, NonZeroUsize::new(1).expect("1"));
    assert!(matches!(
        resolved.sns,
        SandboxSnsConfig::Real { ref endpoint_arns } if endpoint_arns.len() == 1
    ));
}

struct FakeBackend;

impl SandboxBackend for FakeBackend {
    async fn send_sandbox_notification(
        &self,
        _recipient: &MacroUserIdStr<'static>,
    ) -> Result<SendNotificationOutcome, Report> {
        Ok(SendNotificationOutcome::FilteredOut)
    }

    async fn mark_message_as_failed(
        &self,
        _message_id: MessageId,
    ) -> Result<StateMachineDecisionC, Report> {
        Ok(StateMachineDecisionC::NoAction)
    }

    async fn poll_email_digests(
        &self,
        _signing_secret: &SigningSecret,
    ) -> Result<ClaimResult<()>, Report> {
        Ok(ClaimResult::Empty)
    }
}

#[tokio::test]
async fn non_tty_session_fails_cleanly_and_renderers_separate_streams() {
    let cli = Cli::try_parse_from([
        "notification_sandbox",
        "--sns-mode",
        "mock",
        "--recipient-email",
        "alice@example.com",
    ])
    .expect("valid cli");
    let mut diag = Vec::new();
    let config = resolve_sandbox_config(
        &cli,
        None,
        None,
        SigningSecret::from_optional_env(None),
        false,
        Cursor::new(""),
        &mut diag,
    )
    .expect("resolved");

    let (_prompt_tx, prompt_rx) = mpsc::unbounded_channel();
    let (log_tx, egress_log_rx) = mpsc::unbounded_channel();
    log_tx
        .send("  [egress] SUCCESS (ok)".to_owned())
        .expect("send log");

    let mut channels = SessionChannels {
        prompt_rx,
        egress_log_rx,
        shutdown: CancellationToken::new(),
    };

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let err = run_session(
        &config,
        &FakeBackend,
        &mut channels,
        false,
        &mut stdout,
        &mut stderr,
    )
    .await
    .expect_err("non-tty session must error cleanly");
    assert!(err.to_string().contains("interactive terminal required"));
    assert!(stdout.is_empty());

    drain_egress_log(&mut channels.egress_log_rx, &mut stderr).expect("drain logs");
    assert!(
        String::from_utf8(stderr)
            .expect("utf8")
            .contains("[egress] SUCCESS")
    );

    let mut out = Vec::new();
    render_send_outcome(
        &mut out,
        &SendNotificationOutcome::Created {
            notification_id: Uuid::nil(),
            recipient_count: 1,
        },
    )
    .expect("render created");
    render_reconcile_decision(&mut out, &StateMachineDecisionC::NoAction).expect("render c");
    render_digest_poll(&mut out, &ClaimResult::Empty).expect("render digest");
    let out_text = String::from_utf8(out).expect("utf8");
    assert!(out_text.contains("Ingress complete"));
    assert!(out_text.contains("NoAction"));
    assert!(out_text.contains("Empty"));

    let mut err_buf = Vec::new();
    write_refusal(&mut err_buf, &TargetRefusal::RealSnsNotConfirmed).expect("write refusal");
    write_error(&mut err_buf, &rootcause::report!("boom")).expect("write error");
    let err_text = String::from_utf8(err_buf).expect("utf8");
    assert!(err_text.contains("notification_sandbox refused:"));
    assert!(err_text.contains("notification_sandbox failed: boom"));
}
