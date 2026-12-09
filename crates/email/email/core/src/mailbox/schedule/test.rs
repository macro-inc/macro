use super::*;

#[test]
fn the_inbox_and_a_folder_of_unknown_role_are_polled_most_often() {
    assert_eq!(
        POLL_SCHEDULE.for_role(Some(FolderRole::Inbox)),
        POLL_SCHEDULE.inbox
    );
    assert_eq!(POLL_SCHEDULE.for_role(None), POLL_SCHEDULE.inbox);
}

#[test]
fn system_folders_share_one_interval_and_user_folders_another() {
    for role in [
        FolderRole::Sent,
        FolderRole::Drafts,
        FolderRole::Archive,
        FolderRole::Trash,
        FolderRole::Junk,
    ] {
        assert_eq!(POLL_SCHEDULE.for_role(Some(role)), POLL_SCHEDULE.system);
    }
    assert_eq!(
        POLL_SCHEDULE.for_role(Some(FolderRole::Other)),
        POLL_SCHEDULE.user
    );
}

#[test]
fn each_kind_of_folder_waits_longer_than_the_inbox() {
    let inbox = POLL_SCHEDULE.inbox;
    for intervals in [POLL_SCHEDULE.system, POLL_SCHEDULE.user] {
        assert!(intervals.subscribed > inbox.subscribed);
        assert!(intervals.unsubscribed > inbox.unsubscribed);
        assert!(intervals.unsubscribed < intervals.subscribed);
    }
}
