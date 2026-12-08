use super::worker::CrmPopulationContext;
use anyhow::Context;
use email_core::crm_population::PopulationDisposition;
use email_types::service::crm_population::CrmPopulationMessage;
use sqs_worker::cleanup_message;
use tracing::Instrument as _;

#[cfg(test)]
mod test;

/// Longest hide SQS accepts for a received message.
const MAX_VISIBILITY_SECONDS: u64 = 12 * 60 * 60;

/// Runs one delivered population and acknowledges it as the domain decides.
pub(super) async fn process_message(
    ctx: &CrmPopulationContext,
    message: &aws_sdk_sqs::types::Message,
) -> anyhow::Result<()> {
    in_job_span(message, process(ctx, message)).await
}

async fn in_job_span(
    message: &aws_sdk_sqs::types::Message,
    work: impl Future<Output = anyhow::Result<()>>,
) -> anyhow::Result<()> {
    let span = tracing::info_span!(
        parent: None,
        "crm.population.process",
        message_id = message.message_id(),
        receive_count = sqs_worker::receive_count(message).map(i64::from),
    );
    sqs_client::email::trace_context::adopt(
        &span,
        message
            .message_attributes()
            .and_then(|attributes| attributes.get(sqs_client::email::trace_context::ATTRIBUTE))
            .and_then(|attribute| attribute.string_value()),
    );
    work.instrument(span.clone()).await.inspect_err(|error| {
        span.in_scope(|| tracing::error!(error = ?error, "CRM population message failed"));
    })
}

async fn process(
    ctx: &CrmPopulationContext,
    message: &aws_sdk_sqs::types::Message,
) -> anyhow::Result<()> {
    // A message that does not decode never will.
    let population = match decode(message) {
        Ok(population) => population,
        Err(error) => {
            if let Err(cleanup_error) = cleanup_message(&ctx.sqs_worker, message).await {
                tracing::error!(error = ?cleanup_error, "Failed to delete an undecodable CRM population");
            }
            return Err(error);
        }
    };

    let receive_count = sqs_worker::receive_count(message).unwrap_or(1);
    let disposition = crate::pubsub::util::keep_invisible(
        message,
        &ctx.sqs_worker,
        ctx.service.process(&population, receive_count),
    )
    .await;

    match disposition {
        PopulationDisposition::Done => cleanup_message(&ctx.sqs_worker, message).await,
        PopulationDisposition::Retry { after } => {
            let seconds = after.as_secs().clamp(1, MAX_VISIBILITY_SECONDS);
            ctx.sqs_worker
                .extend_visibility(message, i32::try_from(seconds).unwrap_or(i32::MAX))
                .await
        }
        PopulationDisposition::LeaveForRedelivery => Ok(()),
    }
}

/// Decoder errors can quote addresses or other payload text. Only their
/// category and position may reach the worker's error logs.
fn decode(message: &aws_sdk_sqs::types::Message) -> anyhow::Result<CrmPopulationMessage> {
    let body = message.body().context("message body not found")?;
    serde_json::from_str(body).map_err(|error| {
        anyhow::anyhow!(
            "invalid CRM population message: {:?} at line {} column {}",
            error.classify(),
            error.line(),
            error.column(),
        )
    })
}
