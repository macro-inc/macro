use clap::{CommandFactory, error::ErrorKind};
use std::sync::{Arc, Mutex};

use ai_billing_core::Entitlement;

use super::*;

const GRANT: &[&str] = &[
    "grant-credits",
    "--user",
    "macro|user@example.com",
    "--amount-cents",
    "1500",
    "--reason",
    "trial adjustment",
];

#[test]
fn command_definition_is_valid() {
    Cli::command().debug_assert();
}

#[test]
fn explicit_target_previews_by_default() {
    let cli = Cli::try_parse_from(
        ["ai-billing", "--env", "dev"]
            .into_iter()
            .chain(GRANT.iter().copied()),
    )
    .unwrap();
    let Command::GrantCredits(grant) = cli.command;
    assert!(matches!(cli.env, Env::Dev));
    assert!(!grant.execute);
    assert_eq!(grant.user.as_ref(), "macro|user@example.com");
    assert_eq!(grant.amount_cents.get(), 1500);
}

#[test]
fn requires_environment_and_rejects_approval_without_execute() {
    let error =
        Cli::try_parse_from(["ai-billing"].into_iter().chain(GRANT.iter().copied())).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::MissingRequiredArgument);

    let error = Cli::try_parse_from(
        ["ai-billing", "--env", "prod"]
            .into_iter()
            .chain(GRANT.iter().copied())
            .chain(["--yes"]),
    )
    .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::MissingRequiredArgument);
}

#[test]
fn unattended_write_requires_both_switches() {
    let cli = Cli::try_parse_from(
        ["ai-billing", "--env", "prod", "--json"]
            .into_iter()
            .chain(GRANT.iter().copied())
            .chain(["--execute", "--yes"]),
    )
    .unwrap();
    let Command::GrantCredits(grant) = cli.command;
    assert!(grant.execute);
    assert!(grant.can_confirm(false, false));
    assert!(cli.json);
}

#[test]
fn rejects_invalid_user_amount_and_grant_id() {
    for (index, value) in [(2, "missing-prefix@example.com"), (4, "0")] {
        let mut grant = GRANT.to_vec();
        grant[index] = value;
        let error = Cli::try_parse_from(["ai-billing", "--env", "dev"].into_iter().chain(grant))
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::ValueValidation);
    }
    let error = Cli::try_parse_from(
        ["ai-billing", "--env", "dev"]
            .into_iter()
            .chain(GRANT.iter().copied())
            .chain(["--grant-id", "not-a-uuid"]),
    )
    .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::ValueValidation);
}

fn grant_args(flags: &[&str]) -> GrantCredits {
    let cli = Cli::try_parse_from(
        ["ai-billing", "--env", "prod"]
            .into_iter()
            .chain(GRANT.iter().copied())
            .chain(flags.iter().copied()),
    )
    .unwrap();
    let Command::GrantCredits(args) = cli.command;
    args
}

struct Entitlements;

impl EntitlementSource for Entitlements {
    async fn entitlement(&self, _: &MacroUserIdStr<'_>) -> ai_billing_core::Result<Entitlement> {
        Ok(Entitlement::personal(
            parse_user("macro|payer@example.com").unwrap(),
            PlanTier::Premium,
        ))
    }

    async fn stripe_customer_id(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> ai_billing_core::Result<Option<String>> {
        unreachable!()
    }

    async fn team_payer(
        &self,
        _: Uuid,
    ) -> ai_billing_core::Result<Option<MacroUserIdStr<'static>>> {
        unreachable!()
    }
}

#[derive(Clone, Default)]
struct Ledger(Arc<Mutex<Vec<Uuid>>>);

impl CreditGrantRepo for Ledger {
    async fn record_credit_grant(
        &self,
        payer: &MacroUserIdStr<'_>,
        grant: &CreditGrant,
    ) -> ai_billing_core::Result<bool> {
        assert_eq!(payer.as_ref(), "macro|payer@example.com");
        let mut entries = self.0.lock().unwrap();
        if entries.contains(&grant.id) {
            return Ok(false);
        }
        entries.push(grant.id);
        Ok(true)
    }

    async fn credit_grant_balance_cents(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> ai_billing_core::Result<i64> {
        Ok(0)
    }
}

#[tokio::test]
async fn refuses_noninteractive_runs_eof_and_no_without_booking() {
    let ledger = Ledger::default();
    let service = CreditGrantService::new(Entitlements, ledger.clone());
    for answer in ["", "no\n"] {
        let args = grant_args(&["--execute"]);
        assert!(!args.can_confirm(false, true));
        assert!(!args.can_confirm(true, false));
        let grant = args.grant();
        let mut prompt = Vec::new();
        let outcome = args
            .run(Env::Prod, grant, &service, |args, env, id, target| {
                args.confirm(env, id, target, answer.as_bytes(), &mut prompt)
            })
            .await
            .unwrap();
        assert!(outcome.is_none());
        assert!(ledger.0.lock().unwrap().is_empty());
        let prompt = String::from_utf8(prompt).unwrap();
        assert!(prompt.contains(
            "1500 cents to payer macro|payer@example.com (Premium plan) for user macro|user@example.com in prod"
        ));
    }
    assert_eq!(ExitCode::from(Outcome::Declined), ExitCode::from(3));
}

#[tokio::test]
async fn reports_dry_run_booked_and_replayed_as_single_json_documents() {
    let ledger = Ledger::default();
    let service = CreditGrantService::new(Entitlements, ledger.clone());
    for (flags, status) in [
        (&[][..], "dry_run"),
        (&["--execute"][..], "booked"),
        (&["--execute"][..], "already_booked"),
    ] {
        let mut flags = flags.to_vec();
        flags.extend(["--grant-id", "019a0f6e-0000-7000-8000-000000000001"]);
        let args = grant_args(&flags);
        let grant = args.grant();
        let mut prompt = Vec::new();
        let result = args
            .run(Env::Prod, grant, &service, |args, env, id, target| {
                assert_eq!(
                    ledger.0.lock().unwrap().len(),
                    usize::from(status == "already_booked")
                );
                args.confirm(env, id, target, b"yes\n".as_slice(), &mut prompt)
            })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(prompt.is_empty(), status == "dry_run");
        let mut output = Vec::new();
        result.render(true, &mut output).unwrap();
        assert_eq!(output.iter().filter(|&&byte| byte == b'\n').count(), 1);
        let json: serde_json::Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(json["status"], status);
        assert_eq!(json["payer"], "macro|payer@example.com");
    }
    assert_eq!(ledger.0.lock().unwrap().len(), 1);
}
