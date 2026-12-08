#[cfg(test)]
mod test;

use std::{
    io::{self, BufRead, Write},
    num::NonZeroU32,
    process::ExitCode,
};

use ai_billing_core::{
    CreditGrant, CreditGrantRepo, CreditGrantService, EntitlementSource, GrantTarget, PlanTier,
};
use clap::{Args, Parser, Subcommand, ValueEnum};
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use rootcause::Report;
use serde::Serialize;

#[derive(Debug, Parser)]
#[command(name = "ai-billing", about = "Operator tools for AI billing")]
pub(crate) struct Cli {
    /// The deployment whose billing account to read or credit.
    #[arg(long, value_enum)]
    pub(crate) env: Env,
    /// Print the grant result as one JSON document.
    #[arg(long, global = true)]
    pub(crate) json: bool,
    #[command(subcommand)]
    pub(crate) command: Command,
}

#[derive(Debug, Clone, Copy, ValueEnum, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Env {
    Dev,
    Prod,
}

impl Env {
    fn as_str(self) -> &'static str {
        match self {
            Self::Dev => "dev",
            Self::Prod => "prod",
        }
    }
}

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Preview or book prepaid AI credit for a user's billing account.
    GrantCredits(GrantCredits),
}

#[derive(Debug, Args)]
pub(crate) struct GrantCredits {
    /// The user, as macro|<email>. A team member's grant credits the team owner's balance.
    #[arg(long, value_parser = parse_user)]
    user: MacroUserIdStr<'static>,
    /// Customer cents to add.
    #[arg(long)]
    amount_cents: NonZeroU32,
    /// Why the grant was issued and by whom. Stored on the ledger entry.
    #[arg(long)]
    reason: String,
    /// Ledger entry ID. Reuse the dry run's ID to make retries safe.
    #[arg(long)]
    grant_id: Option<Uuid>,
    /// Book the grant. The default is a dry run.
    #[arg(long)]
    pub(crate) execute: bool,
    /// Approve the write without an interactive prompt.
    #[arg(long, requires = "execute")]
    yes: bool,
}

fn parse_user(value: &str) -> Result<MacroUserIdStr<'static>, &'static str> {
    MacroUserIdStr::try_from(value.to_owned()).map_err(|_| "expected a Macro user ID")
}

impl GrantCredits {
    pub(crate) fn grant(&self) -> CreditGrant {
        CreditGrant {
            id: self.grant_id.unwrap_or_else(macro_uuid::generate_uuid_v7),
            amount_cents: self.amount_cents,
            note: format!("manual grant: {}", self.reason),
        }
    }

    pub(crate) fn can_confirm(&self, stdin_is_terminal: bool, stderr_is_terminal: bool) -> bool {
        self.yes || (stdin_is_terminal && stderr_is_terminal)
    }

    pub(crate) fn confirm(
        &self,
        env: Env,
        grant_id: Uuid,
        target: &GrantTarget,
        mut input: impl BufRead,
        mut prompt: impl Write,
    ) -> io::Result<bool> {
        if self.yes {
            return Ok(true);
        }

        write!(
            prompt,
            "Grant {} cents to payer {} ({:?} plan) for user {} in {} (grant {grant_id})? Type yes to approve: ",
            self.amount_cents,
            target.payer(),
            target.tier(),
            self.user,
            env.as_str()
        )?;
        prompt.flush()?;
        drop(prompt);

        let mut answer = String::new();
        input.read_line(&mut answer)?;
        Ok(answer.trim() == "yes")
    }

    pub(crate) async fn run<E: EntitlementSource, R: CreditGrantRepo>(
        self,
        env: Env,
        grant: CreditGrant,
        service: &CreditGrantService<E, R>,
        confirm: impl FnOnce(&Self, Env, Uuid, &GrantTarget) -> io::Result<bool>,
    ) -> Result<Option<GrantResult>, Report> {
        let target = service.target(&self.user).await?;
        let status = if self.execute {
            if !confirm(&self, env, grant.id, &target)? {
                return Ok(None);
            }
            eprintln!(
                "Booking grant {} in {}. Reuse this ID when retrying.",
                grant.id,
                env.as_str()
            );
            if service.grant(&target, &grant).await? {
                GrantStatus::Booked
            } else {
                GrantStatus::AlreadyBooked
            }
        } else {
            GrantStatus::DryRun
        };

        let balance_cents = service.balance_cents(target.payer()).await?;
        Ok(Some(GrantResult {
            env,
            status,
            user: self.user,
            payer: target.payer().clone(),
            plan: target.tier(),
            balance_cents,
            amount_cents: grant.amount_cents,
            grant_id: grant.id,
            note: grant.note,
        }))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum GrantStatus {
    DryRun,
    Booked,
    AlreadyBooked,
}

#[derive(Serialize)]
pub(crate) struct GrantResult {
    env: Env,
    status: GrantStatus,
    user: MacroUserIdStr<'static>,
    payer: MacroUserIdStr<'static>,
    plan: PlanTier,
    balance_cents: i64,
    amount_cents: NonZeroU32,
    grant_id: Uuid,
    note: String,
}

impl GrantResult {
    pub(crate) fn render(&self, json: bool, mut output: impl Write) -> Result<(), Report> {
        if json {
            writeln!(output, "{}", serde_json::to_string(self)?)?;
            return Ok(());
        }

        writeln!(output, "env:      {}", self.env.as_str())?;
        writeln!(output, "user:     {}", self.user)?;
        writeln!(output, "payer:    {} ({:?} plan)", self.payer, self.plan)?;
        writeln!(output, "balance:  {} cents", self.balance_cents)?;
        writeln!(
            output,
            "grant:    {} cents, id {}",
            self.amount_cents, self.grant_id
        )?;
        writeln!(output, "note:     {}", self.note)?;
        match self.status {
            GrantStatus::DryRun => writeln!(
                output,
                "dry run. Re-run with --execute --grant-id {}",
                self.grant_id
            ),
            GrantStatus::Booked => writeln!(output, "booked"),
            GrantStatus::AlreadyBooked => {
                writeln!(output, "grant {} was already booked", self.grant_id)
            }
        }?;
        Ok(())
    }
}

pub(crate) enum Outcome {
    Success,
    Failed,
    Declined,
}

impl From<Outcome> for ExitCode {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Success => Self::SUCCESS,
            Outcome::Failed => Self::FAILURE,
            Outcome::Declined => Self::from(3),
        }
    }
}
