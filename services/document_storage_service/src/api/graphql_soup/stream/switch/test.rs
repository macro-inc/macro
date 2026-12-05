use super::*;
use rootcause::Report;
use std::sync::atomic::{AtomicUsize, Ordering};
use {feature_flags_core::FlagSnapshot, feature_flags_core::FlagValue};

/// Answers every service read with `answer` and counts the reads.
struct Flags {
    answer: Result<Option<bool>, ()>,
    reads: AtomicUsize,
}

impl Flags {
    fn new(answer: Result<Option<bool>, ()>) -> Self {
        Self {
            answer,
            reads: AtomicUsize::new(0),
        }
    }
}

impl ServiceFeatureFlags for Flags {
    async fn load_service(&self, context: ServiceContext) -> Result<FlagSnapshot, Report> {
        assert_eq!(context.distinct_id(), "document-storage-service");
        self.reads.fetch_add(1, Ordering::SeqCst);
        match self.answer {
            Ok(Some(enabled)) => Ok(FlagSnapshot::new([(
                DISABLE_FLAG.to_owned(),
                FlagValue::Boolean(enabled),
            )])),
            Ok(None) => Ok(FlagSnapshot::default()),
            Err(()) => Err(rootcause::report!("PostHog unavailable")),
        }
    }
}

fn reads(switch: &SyncStreamSwitch<Flags>) -> usize {
    match switch {
        SyncStreamSwitch::On => 0,
        SyncStreamSwitch::Flag { flags, .. } => flags.reads.load(Ordering::SeqCst),
    }
}

fn switch(answer: Result<Option<bool>, ()>) -> SyncStreamSwitch<Flags> {
    SyncStreamSwitch::new(Environment::Production, Flags::new(answer))
}

#[tokio::test]
async fn the_flag_turns_streams_off() {
    assert!(switch(Ok(Some(true))).disabled().await);
    assert!(!switch(Ok(Some(false))).disabled().await);
    assert!(!switch(Ok(None)).disabled().await);
}

#[tokio::test]
async fn streams_stay_on_when_the_flag_cannot_be_read() {
    assert!(!switch(Err(())).disabled().await);
}

#[tokio::test]
async fn a_local_stack_is_never_switched_off() {
    let switch = SyncStreamSwitch::new(Environment::Local, Flags::new(Ok(Some(true))));
    assert!(!switch.disabled().await);
    assert_eq!(reads(&switch), 0);
}

#[tokio::test(start_paused = true)]
async fn one_read_serves_every_stream_start_for_its_ttl() {
    let switch = switch(Ok(Some(true)));
    for _ in 0..5 {
        assert!(switch.disabled().await);
    }
    assert_eq!(reads(&switch), 1);

    tokio::time::advance(FLAG_TTL).await;
    assert!(switch.disabled().await);
    assert_eq!(reads(&switch), 2);
}
