use super::*;
use feature_flags_core::{FlagSnapshot, FlagValue};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Flags answered from a fixed result, counting loads.
struct CountingFlags {
    result: Result<FlagSnapshot, String>,
    loads: AtomicUsize,
}

impl CountingFlags {
    fn new(result: Result<FlagSnapshot, String>) -> Self {
        Self {
            result,
            loads: AtomicUsize::new(0),
        }
    }
}

impl FeatureFlags for CountingFlags {
    async fn load(&self, _user_id: &MacroUserIdStr<'_>) -> Result<FlagSnapshot, rootcause::Report> {
        self.loads.fetch_add(1, Ordering::SeqCst);
        self.result
            .clone()
            .map_err(|message| rootcause::report!("{message}").into_dynamic())
    }
}

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|someone@example.com".to_owned()).expect("valid user id")
}

fn with(flag: bool) -> FlagSnapshot {
    FlagSnapshot::new([(MCP_EVENTS_FLAG.to_owned(), FlagValue::Boolean(flag))])
}

fn with_both(events: bool, chatgpt: bool) -> FlagSnapshot {
    FlagSnapshot::new([
        (MCP_EVENTS_FLAG.to_owned(), FlagValue::Boolean(events)),
        (
            MCP_EVENTS_CHATGPT_FLAG.to_owned(),
            FlagValue::Boolean(chatgpt),
        ),
    ])
}

/// MCP Events on, ChatGPT's profile off.
const MCP_ONLY: McpEventsAccess = McpEventsAccess {
    events: true,
    chatgpt: false,
};

#[tokio::test]
async fn the_flag_turns_mcp_events_on_and_off() {
    let on = FlaggedMcpEvents::new(CountingFlags::new(Ok(with(true))));
    assert_eq!(on.access_for(&user()).await, Ok(MCP_ONLY));
    let off = FlaggedMcpEvents::new(CountingFlags::new(Ok(with(false))));
    assert_eq!(off.access_for(&user()).await, Ok(McpEventsAccess::OFF));
    let missing = FlaggedMcpEvents::new(CountingFlags::new(Ok(FlagSnapshot::default())));
    assert_eq!(missing.access_for(&user()).await, Ok(McpEventsAccess::OFF));
}

#[tokio::test]
async fn a_failed_load_is_unavailable() {
    let failing = FlaggedMcpEvents::new(CountingFlags::new(Err("posthog down".to_owned())));
    assert_eq!(
        failing.access_for(&user()).await,
        Err(McpRolloutUnavailable)
    );
}

#[tokio::test(start_paused = true)]
async fn an_answer_is_remembered_for_its_lifetime_then_loaded_again() {
    let rollout = FlaggedMcpEvents::new(CountingFlags::new(Ok(with(true))));
    for _ in 0..3 {
        rollout.access_for(&user()).await.expect("answer");
    }
    assert_eq!(rollout.flags.loads.load(Ordering::SeqCst), 1);

    tokio::time::advance(DECISION_LIFETIME).await;
    rollout.access_for(&user()).await.expect("answer");
    assert_eq!(rollout.flags.loads.load(Ordering::SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn a_failure_is_remembered_too() {
    let rollout = FlaggedMcpEvents::new(CountingFlags::new(Err("timed out".to_owned())));
    for _ in 0..3 {
        assert_eq!(
            rollout.access_for(&user()).await,
            Err(McpRolloutUnavailable)
        );
    }
    assert_eq!(rollout.flags.loads.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_local_stack_is_on_without_the_flag_but_follows_it_when_set() {
    let unset = FlaggedMcpEvents::new(CountingFlags::new(Ok(FlagSnapshot::default())))
        .with_on_without_flag(true);
    assert_eq!(unset.access_for(&user()).await, Ok(McpEventsAccess::ON));
    let unreadable = FlaggedMcpEvents::new(CountingFlags::new(Err("no key".to_owned())))
        .with_on_without_flag(true);
    assert_eq!(
        unreadable.access_for(&user()).await,
        Ok(McpEventsAccess::ON)
    );
    let off = FlaggedMcpEvents::new(CountingFlags::new(Ok(with_both(false, false))))
        .with_on_without_flag(true);
    assert_eq!(off.access_for(&user()).await, Ok(McpEventsAccess::OFF));
}

#[tokio::test]
async fn chatgpts_profile_needs_its_own_flag_and_mcp_events() {
    use webhook_core::mcp::models::McpDeliveryProfile::{Chatgpt, Mcp};
    for (events, chatgpt, mcp_allowed, chatgpt_allowed) in [
        (true, true, true, true),
        (true, false, true, false),
        (false, true, false, false),
        (false, false, false, false),
    ] {
        let rollout = FlaggedMcpEvents::new(CountingFlags::new(Ok(with_both(events, chatgpt))));
        let access = rollout.access_for(&user()).await.expect("answer");
        assert_eq!(access, McpEventsAccess { events, chatgpt });
        assert_eq!(access.allows(Mcp), mcp_allowed, "{events} {chatgpt}");
        assert_eq!(
            access.allows(Chatgpt),
            chatgpt_allowed,
            "{events} {chatgpt}"
        );
    }
}
