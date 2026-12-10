//! The flag read's span ends with the read, never with a background refresh.
//! Its own binary: a scoped subscriber shares the callsite interest cache with
//! every other test in a process.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use agent_permissions_outbound::flag::{FLAG_TTL, PermissionsFlag};
use feature_flags_core::{FeatureFlags, FlagSnapshot, FlagValue};
use macro_user_id::user_id::MacroUserIdStr;
use tracing_subscriber::layer::SubscriberExt as _;

/// Answers on, or never answers once `hang` is set.
struct Hanging(Arc<AtomicBool>);

impl FeatureFlags for Hanging {
    async fn load(&self, _: &MacroUserIdStr<'_>) -> Result<FlagSnapshot, rootcause::Report> {
        if self.0.load(Ordering::SeqCst) {
            std::future::pending::<()>().await;
        }
        Ok(FlagSnapshot::new([(
            "enable-agent-permissions".to_owned(),
            FlagValue::Boolean(true),
        )]))
    }
}

/// Names of the spans that have closed, in order.
#[derive(Clone, Default)]
struct Closed(Arc<Mutex<Vec<&'static str>>>);

impl<S> tracing_subscriber::Layer<S> for Closed
where
    S: tracing::Subscriber + for<'a> tracing_subscriber::registry::LookupSpan<'a>,
{
    fn on_close(&self, id: tracing::span::Id, ctx: tracing_subscriber::layer::Context<'_, S>) {
        if let Some(span) = ctx.span(&id) {
            self.0.lock().unwrap().push(span.name());
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_stale_read_span_closes_before_its_background_refresh() {
    let closed = Closed::default();
    tracing::subscriber::set_global_default(tracing_subscriber::registry().with(closed.clone()))
        .unwrap();
    let hang = Arc::new(AtomicBool::new(false));
    let flag = PermissionsFlag::new(Some(Hanging(Arc::clone(&hang))));
    let alice = MacroUserIdStr::try_from("macro|alice@example.com".to_owned()).unwrap();
    assert!(flag.enabled(&alice).await);
    hang.store(true, Ordering::SeqCst);
    tokio::time::advance(FLAG_TTL).await;
    closed.0.lock().unwrap().clear();

    // Stale: answered at once while a refresh hangs on PostHog.
    assert!(flag.enabled(&alice).await);
    assert_eq!(
        *closed.0.lock().unwrap(),
        vec!["agent_permissions.flag"],
        "the read's span ends with the read, not with the refresh"
    );
}
