//! Bills paying teams' unbilled members at their next invoice: each plan's
//! seat count is raised to the members on that plan with no proration, so
//! nothing is charged now and the renewal (or the first charge after a trial)
//! bills every seat. A dry run by default; `--apply` changes the seats. See
//! `crates/teams/AGENTS.md` and the `bill_unbilled_seats_*` just recipes.

use std::str::FromStr;

use anyhow::Context;
use clap::Parser;
use database_env_vars::DatabaseUrl;
use macro_entrypoint::MacroEntrypoint;
use sqlx::postgres::PgPoolOptions;
use teams::{
    domain::{
        model::{PlanPrices, SeatPrices},
        team_service::seat_repair::{RepairMode, SeatRepair, bill_unbilled_seats_at_renewal},
    },
    outbound::{customer_repo::CustomerRepositoryImpl, team_repo::TeamRepositoryImpl},
};

/// Seat prices use the same variables as authentication_service.
#[derive(Parser)]
#[command(about = "Bill paying teams' unbilled members at their next invoice")]
struct Args {
    /// A team to repair; repeat for several.
    #[arg(long = "team", required = true)]
    teams: Vec<uuid::Uuid>,
    /// Raise the seat counts. Without it, only report what would change.
    #[arg(long)]
    apply: bool,
    #[arg(long, env = "STRIPE_SECRET_KEY", hide_env_values = true)]
    stripe_secret_key: String,
    #[arg(long, env = "STRIPE_PRICE_ID")]
    premium_monthly: String,
    #[arg(long, env = "STRIPE_BUSINESS_MONTHLY_PRICE_ID")]
    business_monthly: Option<String>,
    #[arg(long, env = "STRIPE_BUSINESS_YEARLY_PRICE_ID")]
    business_yearly: Option<String>,
    /// The original monthly Max price: legacy once `max_monthly` is set.
    #[arg(long, env = "STRIPE_MAX_PRICE_ID")]
    max_original: Option<String>,
    #[arg(long, env = "STRIPE_MAX_MONTHLY_PRICE_ID")]
    max_monthly: Option<String>,
    #[arg(long, env = "STRIPE_MAX_YEARLY_PRICE_ID")]
    max_yearly: Option<String>,
}

fn price(id: &Option<String>) -> anyhow::Result<Option<stripe::PriceId>> {
    id.as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(|id| {
            anyhow::ensure!(id.starts_with("price_"), "not a Stripe price id: {id}");
            stripe::PriceId::from_str(id).context("invalid Stripe price id")
        })
        .transpose()
}

impl Args {
    /// The seat prices, as authentication_service builds them.
    fn seat_prices(&self) -> anyhow::Result<SeatPrices> {
        let (max_monthly, max_legacy) = match price(&self.max_monthly)? {
            Some(monthly) => (
                Some(monthly),
                price(&self.max_original)?.into_iter().collect(),
            ),
            None => (price(&self.max_original)?, Vec::new()),
        };
        Ok(SeatPrices {
            premium: PlanPrices {
                monthly: price(&Some(self.premium_monthly.clone()))?,
                ..Default::default()
            },
            business: PlanPrices {
                monthly: price(&self.business_monthly)?,
                yearly: price(&self.business_yearly)?,
                legacy: Vec::new(),
            },
            max: PlanPrices {
                monthly: max_monthly,
                yearly: price(&self.max_yearly)?,
                legacy: max_legacy,
            },
        })
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    MacroEntrypoint::default().init();
    let args = Args::parse();
    let mode = if args.apply {
        RepairMode::Apply
    } else {
        RepairMode::DryRun
    };

    let database_url = DatabaseUrl::new().context("DATABASE_URL must be provided")?;
    let db = PgPoolOptions::new()
        .min_connections(1)
        .max_connections(5)
        .connect(database_url.as_ref())
        .await
        .context("could not connect to db")?;
    let teams = TeamRepositoryImpl::new(db.clone());
    let customers = CustomerRepositoryImpl::new(
        stripe::Client::new(args.stripe_secret_key.clone()),
        args.seat_prices()?,
        db,
    );

    println!("mode={}", if args.apply { "apply" } else { "dry-run" });
    let mut failed = 0;
    for team_id in &args.teams {
        match bill_unbilled_seats_at_renewal(&teams, &customers, team_id, mode).await {
            Ok(SeatRepair::Skipped { reason }) => println!("team={team_id} skipped={reason}"),
            Ok(SeatRepair::Seats {
                subscription_id,
                plans,
                applied,
            }) => {
                let seats = plans
                    .iter()
                    .map(|seats| {
                        format!(
                            "{}: billed {} members {} unbilled {}",
                            seats.plan,
                            seats.billed,
                            seats.members,
                            seats.unbilled()
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("; ");
                println!("team={team_id} subscription={subscription_id} applied={applied} {seats}");
            }
            Err(error) => {
                failed += 1;
                eprintln!("team={team_id} failed: {error:?}");
            }
        }
    }
    anyhow::ensure!(failed == 0, "{failed} team(s) failed");
    Ok(())
}
