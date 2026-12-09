//! Interactive terminal implementations of `notification_core` digest checkers.

use std::time::Duration;

use macro_user_id::user_id::MacroUserIdStr;
use notification_core::models::email_notification_digest::ports::{
    LastOnlineChecker, PushNotificationChecker, UserExistenceChecker,
};
use rootcause::{Report, report};

use crate::core::config::minutes_to_duration;

/// Prompts the operator to decide whether a given user exists.
pub(crate) struct InteractiveUserExistenceChecker;

impl UserExistenceChecker for InteractiveUserExistenceChecker {
    async fn user_exists<'a>(&self, id: MacroUserIdStr<'a>) -> Result<bool, Report> {
        inquire::Confirm::new(&format!("Does user \"{id}\" have a Macro account?"))
            .with_default(true)
            .prompt()
            .map_err(|err| report!("interactive prompt failed: {err}"))
    }
}

/// Prompts the operator to decide whether push notifications are enabled for a user.
pub(crate) struct InteractivePushNotificationChecker;

impl PushNotificationChecker for InteractivePushNotificationChecker {
    async fn push_notification_enabled<'a>(
        &self,
        user: MacroUserIdStr<'a>,
    ) -> Result<bool, Report> {
        inquire::Confirm::new(&format!(
            "Does user \"{user}\" have push notifications enabled?"
        ))
        .with_default(true)
        .prompt()
        .map_err(|err| report!("interactive prompt failed: {err}"))
    }
}

/// Prompts the operator to provide how long since a user was last online.
pub(crate) struct InteractiveLastOnlineChecker;

impl LastOnlineChecker for InteractiveLastOnlineChecker {
    async fn last_online_checker<'a>(&self, user: MacroUserIdStr<'a>) -> Result<Duration, Report> {
        let minutes: u64 =
            inquire::CustomType::new(&format!("Minutes since user \"{user}\" was last online?"))
                .with_default(60)
                .prompt()
                .map_err(|err| report!("interactive prompt failed: {err}"))?;
        Ok(minutes_to_duration(minutes))
    }
}
