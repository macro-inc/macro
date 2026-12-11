//! Who may use event triggers, decided per routine owner by a PostHog flag.

use std::future::Future;

use feature_flags_core::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;

#[cfg(test)]
mod test;

/// PostHog rollout shared with the web app's trigger menu.
pub const EVENT_ROUTINES_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_EVENT_ROUTINES;

/// PostHog rollout of the `email.labeled` trigger, on top of
/// [`EVENT_ROUTINES_FLAG`], shared with the web app's trigger menu.
pub const EMAIL_LABELED_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_EMAIL_LABELED_TRIGGER;

/// PostHog rollout of the `task.due` and `task.starting` triggers, on top
/// of [`EVENT_ROUTINES_FLAG`], shared with the web app's trigger menu.
pub const TASK_DATE_TRIGGERS_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_TASK_DATE_TRIGGERS;

/// PostHog rollout of sub-routine definitions (a routine's `sub_routines`
/// and a spawned routine's `inputs`). Replicas older than them refuse a task
/// holding either, so they are written only once every replica reads them.
pub const SUB_ROUTINES_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_ROUTINE_SUB_ROUTINES;

/// Whether a user may save event triggers and have them run.
pub trait EventRoutineRollout: Send + Sync + 'static {
    /// A failed flag load is an error; each caller decides its fallback.
    fn enabled_for(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, Report>> + Send;

    /// Whether a user may save `email.labeled` triggers and have them run.
    fn email_labels_enabled_for(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, Report>> + Send;

    /// Whether a user may save `task.due` and `task.starting` triggers and
    /// have them run.
    fn task_dates_enabled_for(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, Report>> + Send;

    /// Whether a user may save routines that define sub-routines, and spawn
    /// them ([`SUB_ROUTINES_FLAG`]).
    fn sub_routines_enabled_for(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<bool, Report>> + Send;
}

/// Composition without flags: event triggers are off for everyone.
#[derive(Debug, Clone, Copy, Default)]
pub struct EventRoutinesOff;

impl EventRoutineRollout for EventRoutinesOff {
    async fn enabled_for(&self, _user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(false)
    }

    async fn email_labels_enabled_for(&self, _user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(false)
    }

    async fn task_dates_enabled_for(&self, _user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(false)
    }

    async fn sub_routines_enabled_for(&self, _user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(false)
    }
}

/// Reads [`EVENT_ROUTINES_FLAG`], [`EMAIL_LABELED_FLAG`] and
/// [`TASK_DATE_TRIGGERS_FLAG`] for each owner. In hosted dev the trigger
/// flags read on while PostHog has no such flag (their `dev` value in
/// `feature-flags.json`); once PostHog has one, PostHog decides.
#[derive(Debug, Clone)]
pub struct FlaggedEventRoutines<F> {
    flags: F,
}

impl<F> FlaggedEventRoutines<F> {
    pub fn new(flags: F) -> Self {
        Self { flags }
    }
}

impl<F: FeatureFlags + 'static> EventRoutineRollout for FlaggedEventRoutines<F> {
    #[tracing::instrument(name = "routine.event_routines_flag", err, skip_all)]
    async fn enabled_for(&self, user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(self.flags.load(user).await?.is_enabled(EVENT_ROUTINES_FLAG))
    }

    #[tracing::instrument(name = "routine.email_labeled_flag", err, skip_all)]
    async fn email_labels_enabled_for(&self, user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(self.flags.load(user).await?.is_enabled(EMAIL_LABELED_FLAG))
    }

    #[tracing::instrument(name = "routine.task_date_triggers_flag", err, skip_all)]
    async fn task_dates_enabled_for(&self, user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(self
            .flags
            .load(user)
            .await?
            .is_enabled(TASK_DATE_TRIGGERS_FLAG))
    }

    #[tracing::instrument(name = "routine.sub_routines_flag", err, skip_all)]
    async fn sub_routines_enabled_for(&self, user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(self.flags.load(user).await?.is_enabled(SUB_ROUTINES_FLAG))
    }
}

/// A deployment without a flag source keeps event triggers off.
impl<R: EventRoutineRollout> EventRoutineRollout for Option<R> {
    async fn enabled_for(&self, user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        match self {
            Some(rollout) => rollout.enabled_for(user).await,
            None => Ok(false),
        }
    }

    async fn email_labels_enabled_for(&self, user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        match self {
            Some(rollout) => rollout.email_labels_enabled_for(user).await,
            None => Ok(false),
        }
    }

    async fn task_dates_enabled_for(&self, user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        match self {
            Some(rollout) => rollout.task_dates_enabled_for(user).await,
            None => Ok(false),
        }
    }

    async fn sub_routines_enabled_for(&self, user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        match self {
            Some(rollout) => rollout.sub_routines_enabled_for(user).await,
            None => Ok(false),
        }
    }
}
