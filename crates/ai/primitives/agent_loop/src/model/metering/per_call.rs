//! Per-provider-call pricing for speed tiers and long-context requests.

use super::{MeteringError, ModelSpeed};
use serde_json::Value;
use std::sync::Arc;
use {ai_usage_core::UsageAmount, ai_usage_core::UsageContext, ai_usage_core::UsageRecorder};
use {
    ai_usage_core::financial::ProviderModel, ai_usage_core::financial::TrustedTokenUsage,
    ai_usage_core::financial::UsageEvidence,
};

#[derive(Clone)]
pub(super) struct PerCallUsage {
    recorder: Arc<dyn UsageRecorder>,
    usage: UsageContext,
    model: String,
    requested: ModelSpeed,
}

impl PerCallUsage {
    pub(super) fn new(
        recorder: Arc<dyn UsageRecorder>,
        usage: UsageContext,
        model: &str,
        requested: ModelSpeed,
    ) -> Self {
        Self {
            recorder,
            usage,
            model: model.to_owned(),
            requested,
        }
    }

    pub(super) fn matches(&self, model: &ProviderModel, body: &Value) -> bool {
        self.model == format!("{}/{}", model.provider(), model.model())
            && match self.requested {
                ModelSpeed::Standard => {
                    body.get("speed").is_none()
                        && body
                            .get("service_tier")
                            .is_none_or(|tier| tier == "default")
                }
                ModelSpeed::Priority => body
                    .get("service_tier")
                    .is_some_and(|tier| tier == "priority"),
                ModelSpeed::Fast => body.get("speed").is_some_and(|speed| speed == "fast"),
                ModelSpeed::Ultrafast => body
                    .get("service_tier")
                    .is_some_and(|tier| tier == "ultrafast"),
            }
    }

    pub(super) fn record(
        &self,
        evidence: UsageEvidence,
        delivered: Option<&str>,
    ) -> Result<(), MeteringError> {
        let UsageEvidence::Reported(tokens) = evidence else {
            return Ok(());
        };
        let priced = price_call(&self.model, self.requested, delivered, tokens)?;
        self.recorder.record(
            self.usage
                .clone()
                .into_event(priced.pricing_id, priced.amount),
        );
        Ok(())
    }
}

/// One provider call's usage under the `ai_pricing` row it bills at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PricedCall {
    /// The row: the bare model name, its delivered tier, and `:long` when the
    /// call's prompt passed the model's long-context threshold.
    pub pricing_id: String,
    /// The billable tokens; reasoning bills at the output rate.
    pub amount: UsageAmount,
}

/// Price one call of `model` (`provider/name`) that asked for `requested`
/// and was served at `delivered` (the provider's own tier or speed word).
/// A tier the provider did not confirm, or one `model` has no price for, is
/// [`MeteringError::Unsupported`]: never priced at a guess.
pub fn price_call(
    model: &str,
    requested: ModelSpeed,
    delivered: Option<&str>,
    tokens: TrustedTokenUsage,
) -> Result<PricedCall, MeteringError> {
    let speed = match delivered {
        Some("default" | "standard") => ModelSpeed::Standard,
        Some("fast") if model.starts_with("anthropic/") => ModelSpeed::Fast,
        // OpenAI renamed priority processing to Fast mode and reports either name.
        Some("priority" | "fast") if model.starts_with("openai/") => ModelSpeed::Priority,
        Some("ultrafast") if model.starts_with("openai/") => ModelSpeed::Ultrafast,
        None if requested == ModelSpeed::Standard => ModelSpeed::Standard,
        _ => {
            tracing::error!(model = %model, "provider did not report a supported billing speed");
            return Err(MeteringError::Unsupported);
        }
    };
    if !speed.billable(model) {
        return Err(MeteringError::Unsupported);
    }
    let bare = model.split_once('/').ok_or(MeteringError::Unsupported)?.1;
    let mut pricing_id = bare.to_owned();
    match speed {
        ModelSpeed::Standard => {}
        ModelSpeed::Priority => pricing_id.push_str(":priority"),
        ModelSpeed::Fast => pricing_id.push_str(":fast"),
        ModelSpeed::Ultrafast => pricing_id.push_str(":ultrafast"),
    }
    // The threshold uses inclusive prompt tokens, per call, not the sum of
    // all prompts in a tool loop. Reasoning is billed as output once.
    if let Some(threshold) = ModelSpeed::long_context_threshold(model)
        && tokens
            .input()
            .saturating_add(tokens.cache_read())
            .saturating_add(tokens.cache_write())
            > threshold
    {
        pricing_id.push_str(":long");
    }
    Ok(PricedCall {
        pricing_id,
        amount: UsageAmount::Tokens {
            input: tokens.input(),
            output: tokens.output() + tokens.reasoning(),
            cache_read: tokens.cache_read(),
            cache_write: tokens.cache_write(),
        },
    })
}

#[cfg(test)]
mod test;
