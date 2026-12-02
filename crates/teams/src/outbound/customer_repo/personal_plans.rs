//! Ending a person's own plan when they join a team: nobody on a team pays
//! for a plan of their own. An active plan is cancelled with its unused time
//! prorated, which Stripe credits to the customer's balance, and that credit
//! is then refunded to the card that paid the plan.

use super::*;

/// The metadata a team subscription carries; a personal one has none.
const TEAM_ID_KEY: &str = "team_id";
/// Recent paid invoices of the plan the refund is taken from, newest first.
/// The unused time is at most one period's charge, so the latest ones cover it.
const REFUND_INVOICES: u64 = 10;
/// Metadata naming the ended subscription on its refunds.
const ENDED_SUBSCRIPTION_KEY: &str = "personal_plan_ended";
/// How much earlier than the cancellation its own invoice may be stamped:
/// Stripe stamps both in the same request, possibly a second apart.
const CANCELLATION_SKEW_SECONDS: i64 = 60;

/// How refunding an ended plan's unused time went, recorded on its span.
#[derive(Debug, Clone, Copy, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
enum RefundOutcome {
    /// A trial or other unpaid plan: nothing was charged.
    NotCharged,
    /// Ended (or taken over by a team) before this call held its guard.
    AlreadyEnded,
    /// The cancellation left no credit to refund.
    NoCredit,
    /// The whole credit went back to the card.
    Refunded,
    /// Part went back; the rest stays on the customer's credit balance.
    PartlyRefunded,
    /// The refund failed; the credit stays on the customer's balance.
    Failed,
}

impl CustomerRepositoryImpl {
    #[tracing::instrument(
        name = "personal_plan.end_all",
        skip_all,
        fields(%customer_id, ended = tracing::field::Empty),
        err
    )]
    pub(super) async fn end_personal_subscriptions(
        &self,
        customer_id: &stripe::CustomerId,
    ) -> Result<Vec<stripe::SubscriptionId>, CustomerError> {
        // The default listing leaves out cancelled subscriptions only, so it
        // also finds a plan that is past due or still in its trial.
        let mut params = stripe::ListSubscriptions::new();
        params.customer = Some(customer_id.clone());
        params.limit = Some(MAX_SUBSCRIPTIONS_PER_CUSTOMER);
        let subscriptions = traced(
            stripe_span!("stripe.subscription.list", %customer_id),
            stripe::Subscription::list(&self.client, &params),
        )
        .await
        .map_err(storage)?;

        let mut ended = Vec::new();
        for subscription in subscriptions.data.iter().filter(|s| is_personal_plan(s)) {
            self.end_personal_subscription(subscription).await?;
            ended.push(subscription.id.clone());
        }
        tracing::Span::current().record("ended", ended.len());
        Ok(ended)
    }

    #[tracing::instrument(
        name = "personal_plan.end",
        skip_all,
        fields(
            subscription_id = %subscription.id,
            status = %subscription.status,
            refund = tracing::field::Empty,
            refunded_amount = tracing::field::Empty,
        ),
        err
    )]
    async fn end_personal_subscription(
        &self,
        subscription: &stripe::Subscription,
    ) -> Result<(), CustomerError> {
        let span = tracing::Span::current();
        let id = &subscription.id;
        let _billing = self.subscription_guard(id, None).await?;
        // Read it again under the guard: a concurrent join may have ended it
        // (and refunded it) already, or a team may have taken it over.
        let subscription = traced(
            stripe_span!("stripe.subscription.retrieve", subscription_id = %id),
            stripe::Subscription::retrieve(&self.client, id, &[]),
        )
        .await
        .map_err(storage)?;
        if !is_personal_plan(&subscription) {
            span.record("refund", RefundOutcome::AlreadyEnded.as_ref());
            return Ok(());
        }
        // Only an active plan was paid for the rest of its period; a trial,
        // or a plan whose payment is outstanding, ends without proration.
        let paid = subscription.status == stripe::SubscriptionStatus::Active;
        let mut params = stripe::CancelSubscription::new();
        if paid {
            params.prorate = Some(true);
            params.invoice_now = Some(true);
        }
        let client = self.idempotent(format!("personal-plan-end:{id}"));
        let ended = traced(
            stripe_span!("stripe.subscription.cancel", subscription_id = %id),
            stripe::Subscription::cancel(&client, id, params),
        )
        .await
        .map_err(storage)?;
        if !paid {
            span.record("refund", RefundOutcome::NotCharged.as_ref());
            return Ok(());
        }

        // The plan has ended either way. A refund that fails leaves the
        // unused time as credit on the customer's balance, so it is logged
        // for support rather than failing the join that ended the plan.
        let outcome = match self.refund_unused_time(&ended).await {
            Ok(Refund { amount, owed }) => {
                span.record("refunded_amount", amount);
                match (amount, owed) {
                    (0, 0) => RefundOutcome::NoCredit,
                    (_, 0) => RefundOutcome::Refunded,
                    _ => {
                        tracing::warn!(
                            refunded = amount,
                            left_as_credit = owed,
                            "the plan's paid invoices could not cover its unused time; the rest stays as credit"
                        );
                        RefundOutcome::PartlyRefunded
                    }
                }
            }
            Err(error) => {
                tracing::error!(
                    error = ?error,
                    "refunding an ended personal plan's unused time failed; it stays as credit on the customer's balance"
                );
                RefundOutcome::Failed
            }
        };
        span.record("refund", outcome.as_ref());
        Ok(())
    }

    /// Refund the credit the cancellation put on the customer's balance to
    /// the cards that paid the plan, newest charge first, then take the
    /// refunded amount off the balance so it is not given twice. The debit
    /// follows every refund that went through, even when a later one fails.
    async fn refund_unused_time(
        &self,
        ended: &stripe::Subscription,
    ) -> Result<Refund, CustomerError> {
        let id = &ended.id;
        let Some(final_invoice) = self.cancellation_invoice(ended).await? else {
            return Ok(Refund::default());
        };
        let credit = final_invoice.total.map_or(0, |total| -total);
        let customer_id = ended.customer.id();
        let customer = traced(
            stripe_span!("stripe.customer.retrieve", %customer_id),
            stripe::Customer::retrieve(&self.client, &customer_id, &[]),
        )
        .await
        .map_err(storage)?;
        // A negative balance is credit. Refund only credit that is still
        // there: an amount the customer owed may already have absorbed it.
        let available = customer.balance.map_or(0, |balance| -balance);
        let owed = credit.min(available);
        if owed <= 0 {
            return Ok(Refund::default());
        }
        let currency = final_invoice
            .currency
            .context("the final invoice of an ended plan has no currency")?;

        let mut params = stripe::ListInvoices::new();
        params.subscription = Some(id.clone());
        params.status = Some(stripe::InvoiceStatus::Paid);
        params.limit = Some(REFUND_INVOICES);
        params.expand = &["data.charge"];
        let invoices = traced(
            stripe_span!("stripe.invoice.list", subscription_id = %id),
            stripe::Invoice::list(&self.client, &params),
        )
        .await
        .map_err(storage)?;

        let mut refunded = 0;
        let mut refund_failed = None;
        for invoice in invoices.data {
            let Some(stripe::Expandable::Object(charge)) = invoice.charge else {
                continue;
            };
            let refundable = charge.amount - charge.amount_refunded;
            let amount = (owed - refunded).min(refundable);
            if amount <= 0 {
                continue;
            }
            let mut refund = stripe::CreateRefund::new();
            refund.charge = Some(charge.id.clone());
            refund.amount = Some(amount);
            refund.metadata = Some(HashMap::from([(
                ENDED_SUBSCRIPTION_KEY.to_owned(),
                id.to_string(),
            )]));
            let client = self.idempotent(format!("personal-plan-refund:{id}:{}", charge.id));
            match traced(
                stripe_span!("stripe.refund.create", charge_id = %charge.id),
                stripe::Refund::create(&client, refund),
            )
            .await
            {
                Ok(_) => refunded += amount,
                Err(error) => {
                    refund_failed = Some(storage(error));
                    break;
                }
            }
            if refunded == owed {
                break;
            }
        }

        if refunded > 0 {
            // A positive balance transaction is a debit: it uses up the
            // credit that was just paid out.
            let mut debit = stripe::CreateCustomerBalanceTransaction::new(refunded, currency);
            debit.description = Some("Unused plan time refunded to card");
            debit.metadata = Some(HashMap::from([(
                ENDED_SUBSCRIPTION_KEY.to_owned(),
                id.to_string(),
            )]));
            let client = self.idempotent(format!("personal-plan-refund-balance:{id}"));
            traced(
                stripe_span!("stripe.customer_balance_transaction.create", %customer_id),
                stripe::Customer::create_balance_transaction(&client, &customer_id, debit),
            )
            .await
            .map_err(|error| {
                tracing::error!(
                    refunded,
                    "refunded an ended plan's unused time to the card but could not take it off the credit balance"
                );
                storage(error)
            })?;
        }
        if let Some(error) = refund_failed {
            tracing::warn!(refunded, owed, "refunding an ended plan stopped part way");
            return Err(error);
        }
        Ok(Refund {
            amount: refunded,
            owed: owed - refunded,
        })
    }

    /// The invoice the cancellation produced, finalized so its credit is on
    /// the customer's balance. `None` when the cancellation invoiced nothing:
    /// the subscription's latest invoice is then an older one, whose credit
    /// is not this plan's unused time.
    async fn cancellation_invoice(
        &self,
        ended: &stripe::Subscription,
    ) -> Result<Option<stripe::Invoice>, CustomerError> {
        let id = &ended.id;
        let Some(latest) = ended.latest_invoice.as_ref() else {
            return Ok(None);
        };
        let invoice = traced(
            stripe_span!("stripe.invoice.retrieve", invoice_id = %latest.id()),
            stripe::Invoice::retrieve(&self.client, &latest.id(), &[]),
        )
        .await
        .map_err(storage)?;
        let of_this_plan = invoice
            .subscription
            .as_ref()
            .is_some_and(|subscription| subscription.id() == *id);
        let from_the_cancellation = match (invoice.created, ended.canceled_at) {
            (Some(created), Some(canceled)) => created >= canceled - CANCELLATION_SKEW_SECONDS,
            _ => false,
        };
        if !of_this_plan || !from_the_cancellation {
            return Ok(None);
        }
        if invoice.status != Some(stripe::InvoiceStatus::Draft) {
            return Ok(Some(invoice));
        }
        // A draft only reaches the balance once finalized, about an hour
        // later on its own: finalize it now.
        let client = self.idempotent(format!("personal-plan-finalize:{id}"));
        let finalized = traced(
            stripe_span!("stripe.invoice.finalize", invoice_id = %invoice.id),
            stripe::Invoice::finalize(
                &client,
                &invoice.id,
                stripe::FinalizeInvoiceParams::default(),
            ),
        )
        .await
        .map_err(storage)?;
        Ok(Some(finalized))
    }

    /// The client with Stripe's idempotency key set to `key`.
    fn idempotent(&self, key: String) -> stripe::Client {
        self.client
            .as_ref()
            .clone()
            .with_strategy(stripe::RequestStrategy::Idempotent(key))
    }
}

/// What refunding an ended plan's unused time paid out, and what is left
/// on the customer's credit balance.
#[derive(Debug, Default)]
struct Refund {
    amount: i64,
    owed: i64,
}

/// A plan of the person's own that is still running: no team metadata, and
/// not cancelled or expired.
fn is_personal_plan(subscription: &stripe::Subscription) -> bool {
    let on_team = subscription
        .metadata
        .get(TEAM_ID_KEY)
        .is_some_and(|team| !team.is_empty());
    let ended = matches!(
        subscription.status,
        stripe::SubscriptionStatus::Canceled | stripe::SubscriptionStatus::IncompleteExpired
    );
    !on_team && !ended
}
