//! Who may use event triggers, decided per routine owner by a PostHog flag.

use std::future::Future;

use feature_flags_core::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;

#[cfg(test)]
mod test;

/// PostHog rollout shared with the web app's trigger menu.
pub const EVENT_ROUTINES_FLAG: &str = "enable-event-routines";

/// PostHog rollout of the `email.labeled` trigger, on top of
/// [`EVENT_ROUTINES_FLAG`], shared with the web app's trigger menu.
pub const EMAIL_LABELED_FLAG: &str = "enable-email-labeled-trigger";

/// PostHog rollout of the `task.due` and `task.starting` triggers, on top
/// of [`EVENT_ROUTINES_FLAG`], shared with the web app's trigger menu.
pub const TASK_DATE_TRIGGERS_FLAG: &str = "enable-task-date-triggers";

/// PostHog rollout of sub-routine definitions (a routine's `sub_routines`
/// and a spawned routine's `inputs`). Replicas older than them refuse a task
/// holding either, so they are written only once every replica reads them.
pub const SUB_ROUTINES_FLAG: &str = "enable-routine-sub-routines";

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
/// [`TASK_DATE_TRIGGERS_FLAG`] for each owner.
#[derive(Debug, Clone)]
pub struct FlaggedEventRoutines<F> {
    flags: F,
    email_labels_without_flag: bool,
    task_dates_without_flag: bool,
    sub_routines_without_flag: bool,
}

impl<F> FlaggedEventRoutines<F> {
    pub fn new(flags: F) -> Self {
        Self {
            flags,
            email_labels_without_flag: false,
            task_dates_without_flag: false,
            sub_routines_without_flag: false,
        }
    }

    /// Whether `email.labeled` is on while PostHog has no such flag: in
    /// development, before the production rollout is set up.
    pub fn with_email_labels_without_flag(mut self, enabled: bool) -> Self {
        self.email_labels_without_flag = enabled;
        self
    }

    /// Whether `task.due` and `task.starting` are on while PostHog has no
    /// such flag: in development, before the production rollout is set up.
    pub fn with_task_dates_without_flag(mut self, enabled: bool) -> Self {
        self.task_dates_without_flag = enabled;
        self
    }

    /// Whether sub-routines are on while PostHog has no such flag, or can't
    /// be read: only on a local stack, whose replicas all run the same code.
    pub fn with_sub_routines_without_flag(mut self, enabled: bool) -> Self {
        self.sub_routines_without_flag = enabled;
        self
    }
}

impl<F: FeatureFlags + 'static> EventRoutineRollout for FlaggedEventRoutines<F> {
    #[tracing::instrument(name = "routine.event_routines_flag", err, skip_all)]
    async fn enabled_for(&self, user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(self.flags.load(user).await?.is_enabled(EVENT_ROUTINES_FLAG))
    }

    #[tracing::instrument(name = "routine.email_labeled_flag", err, skip_all)]
    async fn email_labels_enabled_for(&self, user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        let snapshot = self.flags.load(user).await?;
        Ok(match snapshot.get(EMAIL_LABELED_FLAG) {
            Some(_) => snapshot.is_enabled(EMAIL_LABELED_FLAG),
            None => self.email_labels_without_flag,
        })
    }

    #[tracing::instrument(name = "routine.task_date_triggers_flag", err, skip_all)]
    async fn task_dates_enabled_for(&self, user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        let snapshot = self.flags.load(user).await?;
        Ok(match snapshot.get(TASK_DATE_TRIGGERS_FLAG) {
            Some(_) => snapshot.is_enabled(TASK_DATE_TRIGGERS_FLAG),
            None => self.task_dates_without_flag,
        })
    }

    #[tracing::instrument(name = "routine.sub_routines_flag", err, skip_all)]
    async fn sub_routines_enabled_for(&self, user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        let snapshot = match self.flags.load(user).await {
            Ok(snapshot) => snapshot,
            // A local stack often has no working PostHog key; its flag
            // can't be read there, so it reads as unset.
            Err(error) if self.sub_routines_without_flag => {
                tracing::debug!(error = %error, "feature flags unavailable; sub-routines on without their flag");
                return Ok(true);
            }
            Err(error) => return Err(error),
        };
        Ok(match snapshot.get(SUB_ROUTINES_FLAG) {
            Some(_) => snapshot.is_enabled(SUB_ROUTINES_FLAG),
            None => self.sub_routines_without_flag,
        })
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
