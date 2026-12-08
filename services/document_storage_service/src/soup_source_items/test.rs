use super::*;
use rootcause::Report;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use {feature_flags_core::FlagSnapshot, feature_flags_core::FlagValue};

/// Answers each service read with the next of `answers` and counts the reads.
/// `Ok(None)` is a healthy snapshot without the flag; `Err(())` a failed read.
struct Flags {
    answers: Mutex<Vec<Result<Option<bool>, ()>>>,
    reads: AtomicUsize,
}

impl Flags {
    fn new(answers: impl IntoIterator<Item = Result<Option<bool>, ()>>) -> Self {
        let mut answers: Vec<_> = answers.into_iter().collect();
        answers.reverse();
        Self {
            answers: Mutex::new(answers),
            reads: AtomicUsize::new(0),
        }
    }

    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
}

impl ServiceFeatureFlags for Flags {
    async fn load_service(&self, context: ServiceContext) -> Result<FlagSnapshot, Report> {
        assert_eq!(context.distinct_id(), "document-storage-service");
        self.reads.fetch_add(1, Ordering::SeqCst);
        let answer = self
            .answers
            .lock()
            .expect("answers lock")
            .pop()
            .expect("an answer for every read");
        match answer {
            Ok(Some(enabled)) => Ok(FlagSnapshot::new([(
                SOURCE_ITEMS_FLAG.to_owned(),
                FlagValue::Boolean(enabled),
            )])),
            Ok(None) => Ok(FlagSnapshot::default()),
            Err(()) => Err(rootcause::report!("PostHog unavailable")),
        }
    }
}

#[tokio::test(start_paused = true)]
async fn the_flag_decides_once() {
    for (answer, enabled) in [(Some(true), true), (Some(false), false), (None, false)] {
        let flags = Flags::new([Ok(answer)]);
        assert_eq!(read_at_startup(&flags).await, enabled);
        assert_eq!(flags.reads(), 1);
    }
}

#[tokio::test(start_paused = true)]
async fn a_failed_read_is_retried() {
    let flags = Flags::new([Err(()), Err(()), Ok(Some(true))]);
    assert!(read_at_startup(&flags).await);
    assert_eq!(flags.reads(), 3);
}

#[tokio::test(start_paused = true)]
async fn reads_stay_off_when_the_flag_cannot_be_read() {
    let flags = Flags::new([Err(()), Err(()), Err(())]);
    assert!(!read_at_startup(&flags).await);
    assert_eq!(flags.reads(), ATTEMPTS as usize);
}
