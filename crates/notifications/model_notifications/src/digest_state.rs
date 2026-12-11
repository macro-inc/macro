use crate::{
    AccountManagerNoticeMetadata, ColleagueJoinedMacro, InviteToTeamMetadata, NewEmailMetadata,
    TeamMemberJoinedMetadata,
};
use invite_email::InviteToMacro;
use {
    notification_core::models::email_notification_digest::EmailBlockList,
    notification_core::models::email_notification_digest::NotificationSetBuilder,
};

#[cfg(test)]
mod test;

/// define a blocklist of notification types which will never be templated into a digest email
pub fn digest_email_block_list() -> EmailBlockList {
    EmailBlockList::new::<NewEmailMetadata>()
        .append::<InviteToTeamMetadata>()
        .append::<InviteToMacro>()
        .append::<invite_email::CallInvite>()
        .append::<ColleagueJoinedMacro>()
        .append::<TeamMemberJoinedMetadata>()
        .append::<AccountManagerNoticeMetadata>()
}
