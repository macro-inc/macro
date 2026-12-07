//! Typed test call sites for the moved domain APIs.
use email_core::scheduled_delivery::state;
pub use email_core::scheduled_delivery::state::{DeliveryClaim, ProviderAcceptance};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;
pub async fn claim_delivery(
    pool: &PgPool,
    link: Uuid,
    message: Uuid,
    lease: i32,
) -> anyhow::Result<Option<DeliveryClaim>> {
    state::claim_delivery(
        &crate::scheduled_delivery_pg::PgDeliveryStore(pool),
        link,
        message,
        lease,
    )
    .await
}
pub async fn begin_submission(
    pool: &PgPool,
    claim: &DeliveryClaim,
    lease: i32,
) -> anyhow::Result<bool> {
    state::begin_submission(
        &crate::scheduled_delivery_pg::PgDeliveryStore(pool),
        claim,
        lease,
    )
    .await
}
pub async fn record_acceptance(
    pool: &PgPool,
    claim: &DeliveryClaim,
    acceptance: &ProviderAcceptance,
) -> anyhow::Result<bool> {
    state::record_acceptance(
        &crate::scheduled_delivery_pg::PgDeliveryStore(pool),
        claim,
        acceptance,
    )
    .await
}
pub async fn release_preparation(
    pool: &PgPool,
    claim: &DeliveryClaim,
    retry: i32,
) -> anyhow::Result<()> {
    state::release_preparation(
        &crate::scheduled_delivery_pg::PgDeliveryStore(pool),
        claim,
        retry,
    )
    .await
}
pub async fn pause_delivery(
    pool: &PgPool,
    claim: &DeliveryClaim,
    unconfirmed: bool,
    retry: i32,
) -> anyhow::Result<()> {
    state::pause_delivery(
        &crate::scheduled_delivery_pg::PgDeliveryStore(pool),
        claim,
        unconfirmed,
        retry,
    )
    .await
}
pub async fn complete_delivery(
    tx: &mut PgConnection,
    claim: &DeliveryClaim,
) -> anyhow::Result<bool> {
    state::complete_delivery(&mut crate::scheduled_delivery_pg::PgDeliveryTx(tx), claim).await
}
