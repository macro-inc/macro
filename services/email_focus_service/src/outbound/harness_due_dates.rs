//! The due date port, backed by the agent harness.
//!
//! The harness holds the model credentials this worker does not. It reads the
//! thread with `universal_input` and meters it against the owner as email focus
//! usage. The cognition service can't do this: it refuses free owners this model
//! and bills paid owners' allowances for work they never asked for.

use std::{sync::Arc, time::Duration};

use macro_user_id::user_id::MacroUserIdStr;
use reqwest::{Client, Url, header::HeaderValue};
use rootcause::Report;
use uuid::Uuid;
use {
    email_core::focus::DueDateExtractor, email_core::focus::DueDateInput,
    email_core::focus::ThreadDates,
};
use {
    macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
    macro_authorization_inbound::INTERNAL_MACRO_USER_ID_HEADER,
};
use {
    universal_input_core::temporal::thread_due_date::DueDateUsage,
    universal_input_core::temporal::thread_due_date::ThreadDueDateRequest,
    universal_input_core::temporal::thread_due_date::ThreadDueDateResponse,
    universal_input_core::temporal::thread_due_date::ThreadMessage,
};

use crate::{
    metrics::{FocusMetrics, Metric},
    outbound::metered::{Prices, UnlessDone, token_counts},
};

#[cfg(test)]
mod test;

/// The harness's internal due date route, under its service URL.
const ROUTE: &str = "universal_input/thread-due-date";
/// One ask's limit. The model's answers take about 0.25 s (p99 about 2 s), but
/// its provider now and then holds one for well over 8 s; a second ask then
/// mostly comes back at once. Both attempts fit inside the Focus service's own
/// 10 s limit, so a slow harness reads as what it is.
const ATTEMPT_TIMEOUT: Duration = Duration::from_secs(4);
/// One more ask after an attempt that got no answer in time or no connection.
const ATTEMPTS: usize = 2;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// Asks the harness for the days a thread's mail names, acting as its owner,
/// and counts each ask, its failures and rejected answers, and the tokens and
/// cost the harness reports.
pub struct HarnessDueDates {
    client: Client,
    url: Url,
    key: HeaderValue,
    metrics: FocusMetrics,
    prices: Arc<Prices>,
    attempt_timeout: Duration,
}

impl HarnessDueDates {
    /// Call the harness at `base` with the internal `key`. No redirects, and no
    /// retries but the one `dates` makes after an ask that got no answer: an
    /// answered ask was metered, so repeating it would repeat provider usage.
    pub fn new(
        base: &str,
        key: &str,
        metrics: FocusMetrics,
        prices: Arc<Prices>,
    ) -> Result<Self, Report> {
        let url = Url::parse(&format!("{}/{ROUTE}", base.trim_end_matches('/')))?;
        let mut key = HeaderValue::from_str(key)?;
        key.set_sensitive(true);
        let client = Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()?;
        Ok(Self {
            client,
            url,
            key,
            metrics,
            prices,
            attempt_timeout: ATTEMPT_TIMEOUT,
        })
    }

    /// Count what one read reports it took, without waiting on anything.
    fn count_usage(&self, usage: &DueDateUsage) {
        let amount = ai_usage_core::UsageAmount::Tokens {
            input: usage.input_tokens,
            output: usage.output_tokens,
            cache_read: usage.cache_read_tokens,
            cache_write: usage.cache_write_tokens,
        };
        if let Some((input, output)) = token_counts(amount) {
            self.metrics.add(Metric::DueDateInputTokens, input);
            self.metrics.add(Metric::DueDateOutputTokens, output);
        }
        if let Some(cost) = self.prices.cost(&usage.model, amount) {
            self.metrics.add(Metric::DueDateCostUsd, cost);
        }
    }
}

impl HarnessDueDates {
    /// Send one ask, again once if the first got no answer in time or no
    /// connection. Such an ask was cut off before the harness answered, so it
    /// was not metered, and the provider's slow answers are rare and brief.
    async fn send(
        &self,
        owner: &MacroUserIdStr<'static>,
        request: &ThreadDueDateRequest,
    ) -> Result<reqwest::Response, Report> {
        let mut attempt = 1;
        loop {
            let mut headers = reqwest::header::HeaderMap::new();
            macro_tower_layers::inject_trace_headers(&mut headers);
            let sent = self
                .client
                .post(self.url.clone())
                .headers(headers)
                .header(INTERNAL_API_KEY_HEADER, self.key.clone())
                .header(INTERNAL_MACRO_USER_ID_HEADER, owner.as_ref())
                .json(request)
                .timeout(self.attempt_timeout)
                .send()
                .await;
            match sent {
                Err(error) if attempt < ATTEMPTS && (error.is_timeout() || error.is_connect()) => {
                    tracing::info!(
                        attempt,
                        timeout = error.is_timeout(),
                        "due date ask got no answer; asking again"
                    );
                    self.metrics.add(Metric::DueDateRetries, 1.0);
                    attempt += 1;
                }
                sent => return sent.map_err(request_failed),
            }
        }
    }
}

/// Without the URL, which needn't reach the logs. Says whether it timed out
/// or found no connection, which the message alone doesn't.
fn request_failed(error: reqwest::Error) -> Report {
    let kind = if error.is_timeout() {
        " (timed out)"
    } else if error.is_connect() {
        " (no connection)"
    } else {
        ""
    };
    rootcause::report!("the harness request failed{kind}: {}", error.without_url())
}

impl DueDateExtractor for HarnessDueDates {
    async fn dates(
        &self,
        owner: &MacroUserIdStr<'static>,
        thread_id: Uuid,
        input: &DueDateInput,
    ) -> Result<ThreadDates, Report> {
        self.metrics.add(Metric::DueDateCalls, 1.0);
        let outcome = UnlessDone::new(&self.metrics, Metric::DueDateFailures);
        let request = ThreadDueDateRequest {
            thread_id,
            subject: input.subject.clone(),
            messages: input
                .messages
                .iter()
                .map(|message| ThreadMessage {
                    written_on: message.written_on,
                    from_owner: message.from_owner,
                    text: message.text.clone(),
                })
                .collect(),
        };
        let response = self.send(owner, &request).await?;
        let status = response.status();
        if !status.is_success() {
            // The status alone: a response body can quote the mail.
            return Err(rootcause::report!("the harness answered {status}"));
        }
        let answer: ThreadDueDateResponse = response.json().await.map_err(request_failed)?;
        // A rejected answer holds no dates, as one naming none would; asking
        // again would get the same answer from the same mail.
        outcome.finish(answer.rejected.then_some(Metric::DueDateRejected));
        if answer.rejected {
            tracing::info!("the harness rejected the model's due date answer");
        }
        if let Some(usage) = &answer.usage {
            self.count_usage(usage);
        }
        Ok(ThreadDates {
            due_on: answer.due_on,
            event_on: answer.event_on,
        })
    }
}
