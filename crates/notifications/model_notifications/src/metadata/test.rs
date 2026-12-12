use super::*;
use crate::NotifEvent;
use {
    notification_core::models::apple::APNSPushNotification,
    notification_core::models::apple::Alert, notification_core::models::apple::AlertDictionary,
    notification_core::models::apple::PushNotificationData,
};

fn uid(value: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(value).unwrap().into_owned()
}

fn utc_datetime(value: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(value)
        .unwrap()
        .with_timezone(&Utc)
}

#[test]
fn calendar_join_requests_name_the_requester_and_the_event() {
    let request = CalendarEventJoinRequestMetadata {
        request_id: Uuid::nil(),
        event_id: Uuid::nil(),
        title: "Design review".into(),
    };
    let event: NotifEvent = serde_json::from_value(
        serde_json::to_value(NotifEvent::CalendarEventJoinRequest(request.clone())).unwrap(),
    )
    .unwrap();
    assert!(matches!(event, NotifEvent::CalendarEventJoinRequest(_)));
    assert_eq!(
        request
            .format_title(Some(uid("macro|teo@macro.com")))
            .unwrap(),
        "teo@macro.com asked to join Design review"
    );
    assert_eq!(request.format_body(None).unwrap(), "Design review");
    let untitled = CalendarEventJoinRequestMetadata {
        title: String::new(),
        ..request
    };
    assert_eq!(untitled.format_body(None).unwrap(), "(No title)");
}

#[test]
fn calendar_join_requests_store_the_key_their_retirement_reads() {
    let request_id = Uuid::now_v7();
    let stored = serde_json::to_value(CalendarEventJoinRequestMetadata {
        request_id,
        event_id: Uuid::nil(),
        title: "Design review".into(),
    })
    .unwrap();
    assert_eq!(stored["requestId"], request_id.to_string());
}

#[test]
fn view_access_notifications_preserve_permission_and_format_copy() {
    let request = EntityAccessRequestedMetadata {
        request_id: Uuid::nil(),
        revision: 1,
        entity_name: "Private document".into(),
        file_type: Some("md".into()),
        access_level: RequestedAccessLevel::View,
    };
    let encoded = serde_json::to_value(&request).unwrap();
    assert_eq!(encoded["accessLevel"], "view");
    let decoded: EntityAccessRequestedMetadata = serde_json::from_value(encoded).unwrap();
    assert_eq!(decoded.access_level, RequestedAccessLevel::View);
    assert!(
        decoded
            .format_title(Some(uid("macro|teo@macro.com")))
            .unwrap()
            .contains("requested view access")
    );
    let granted = EntityAccessGrantedMetadata {
        request_id: request.request_id,
        revision: 2,
        entity_name: request.entity_name,
        file_type: request.file_type,
        access_level: RequestedAccessLevel::View,
    };
    assert!(
        granted
            .format_title(Some(uid("macro|owner@macro.com")))
            .unwrap()
            .contains("granted you view access")
    );
}

#[test]
fn runtime_access_removal_names_the_owner_the_runtime_and_the_stopped_agents() {
    let stopped = |names: &[&str]| RuntimeAccessRemovedMetadata {
        runtime_name: "Studio Mac".into(),
        agents: names
            .iter()
            .map(|name| StoppedAgent {
                bot_id: Uuid::nil(),
                name: (*name).to_owned(),
            })
            .collect(),
    };
    let owner = || Some(uid("macro|owner@macro.com"));

    assert_eq!(
        stopped(&["Scout"]).format_title(owner()).unwrap(),
        "owner@macro.com removed your access to Studio Mac"
    );
    assert_eq!(
        stopped(&["Scout"]).format_body(owner()).unwrap(),
        "Scout has stopped."
    );
    assert_eq!(
        stopped(&["Scout", "Ranger"]).format_body(owner()).unwrap(),
        "Scout and Ranger have stopped."
    );
    assert_eq!(
        stopped(&["Scout", "Ranger", "Pilot"])
            .format_body(owner())
            .unwrap(),
        "Scout and 2 others have stopped."
    );
}

fn channel_reaction() -> ChannelMessageReactionMetadata {
    ChannelMessageReactionMetadata {
        message_id: "message-1".to_string(),
        thread_id: None,
        message_content: "This is a useful message".to_string(),
        emoji: "👍".to_string(),
        common: CommonChannelMetadata {
            channel_type: ChannelType::Public,
            channel_name: "general".to_string(),
        },
        sender_profile_picture_url: None,
    }
}

#[test]
fn channel_reaction_formats_push_copy() {
    let reaction = channel_reaction();
    assert_eq!(
        reaction
            .format_title(Some(uid("macro|teo@macro.com")))
            .unwrap(),
        "teo"
    );
    assert_eq!(
        reaction.format_body(None).unwrap(),
        "Reacted 👍 to: “This is a useful message”\n#general"
    );
    let apns = reaction
        .as_apns(
            Some(uid("macro|teo@macro.com")),
            &EntityType::Channel.with_entity_str("channel-1"),
            Uuid::nil(),
        )
        .unwrap();
    assert!(matches!(
        apns.aps.alert,
        Some(Alert::Dictionary(AlertDictionary {
            title: Some(ref title),
            body: Some(ref body),
            ..
        })) if title == "teo"
            && body == "Reacted 👍 to: “This is a useful message”\n#general"
    ));

    let mut multiline = channel_reaction();
    multiline.message_content = "First line\nsecond line".to_string();
    assert_eq!(
        multiline.format_body(None).unwrap(),
        "Reacted 👍 to: “First line second line”\n#general"
    );
}

#[test]
fn channel_reaction_shortens_a_long_message_and_keeps_the_emoji_whole() {
    let mut long = channel_reaction();
    long.emoji = "🧑🏽‍💻".to_string();
    long.message_content = "word ".repeat(40);
    let body = long.format_body(None).unwrap();
    let (reacted, place) = body.split_once('\n').unwrap();
    assert!(reacted.starts_with("Reacted 🧑🏽‍💻 to: “word word"));
    assert!(reacted.ends_with("…”"));
    assert_eq!(
        reacted.chars().count(),
        "Reacted 🧑🏽‍💻 to: “”…".chars().count() + CHANNEL_REACTION_EXCERPT_MAX_CHARS
    );
    assert_eq!(place, "#general");
}

#[test]
fn channel_reaction_never_cuts_a_character_in_half() {
    let mut flag = channel_reaction();
    flag.message_content = format!("{}🇨🇦 and more", "a".repeat(79));
    let body = flag.format_body(None).unwrap();
    assert_eq!(
        body,
        format!("Reacted 👍 to: “{}🇨🇦…”\n#general", "a".repeat(79))
    );
}

#[test]
fn channel_reaction_keeps_a_character_of_many_marks_within_the_push_budget() {
    let mut marks = channel_reaction();
    marks.message_content = format!("ok a{}", "\u{301}".repeat(2100));
    let body = marks.format_body(None).unwrap();
    assert_eq!(body, "Reacted 👍 to: “ok …”\n#general");
}

#[test]
fn channel_reaction_to_a_message_without_text_names_your_message() {
    let mut attachment = channel_reaction();
    attachment.message_content = String::new();
    assert_eq!(
        attachment.format_body(None).unwrap(),
        "Reacted 👍 to your message\n#general"
    );
}

#[test]
fn channel_reaction_in_a_direct_message_names_no_place() {
    let mut dm = channel_reaction();
    dm.common.channel_type = ChannelType::DirectMessage;
    assert_eq!(
        dm.format_body(None).unwrap(),
        "Reacted 👍 to: “This is a useful message”"
    );
}

#[test]
fn channel_reaction_round_trips_as_notif_event() {
    let value = serde_json::json!({
        "tag": "channel_message_reaction",
        "content": serde_json::to_value(channel_reaction()).unwrap(),
    });
    let event: NotifEvent = serde_json::from_value(value).unwrap();
    assert!(matches!(event, NotifEvent::ChannelMessageReaction(_)));
}

#[test]
fn channel_access_request_round_trips_and_names_the_channel() {
    let value = serde_json::json!({
        "tag": "channel_access_requested",
        "content": {
            "requestId": "00000000-0000-0000-0000-000000000001",
            "channelType": "private",
            "channelName": "design",
        },
    });
    let event: NotifEvent = serde_json::from_value(value).unwrap();
    let NotifEvent::ChannelAccessRequested(request) = &event else {
        panic!("expected a channel access request, got {event:?}");
    };
    assert_eq!(request.request_id, Uuid::from_u128(1));
    assert_eq!(
        event
            .format_title(Some(uid("macro|teo@macro.com")))
            .unwrap(),
        "teo@macro.com asked to join #design"
    );
    assert_eq!(event.format_body(None).unwrap(), "#design");
}

fn github_pr_common() -> GithubPrNotificationCommon {
    GithubPrNotificationCommon {
        foreign_entity_id: Uuid::parse_str("11111111-1111-4111-8111-111111111111").unwrap(),
        github_key: "macro/app/pull/42".to_string(),
        owner: "macro".to_string(),
        repo: "app".to_string(),
        number: 42,
        url: "https://github.com/macro/app/pull/42".to_string(),
        display_name: "macro/app#42".to_string(),
        title: "Add GitHub PR notifications".to_string(),
        sender_github_login: Some("octocat".to_string()),
        sender_github_user_id: Some("12345".to_string()),
        sender_github_avatar_url: Some(
            "https://avatars.githubusercontent.com/u/12345?v=4".to_string(),
        ),
    }
}

fn github_pr_status_changed() -> GithubPrStatusChanged {
    GithubPrStatusChanged {
        common: github_pr_common(),
        status: GithubPrEventStatus::Merged,
        action: GithubPrEventAction::Closed,
        previous_status: Some(GithubPrEventStatus::Open),
        head_branch: Some("feature/github-pr-notifications".to_string()),
        base_branch: Some("main".to_string()),
        merged_at: Some(utc_datetime("2026-05-25T18:54:21Z")),
    }
}

fn github_pr_check_run(state: GithubPrCheckRunState) -> GithubPrCheckRun {
    let conclusion = match state {
        GithubPrCheckRunState::Completed => "success",
        GithubPrCheckRunState::Failed => "failure",
    };

    GithubPrCheckRun {
        common: github_pr_common(),
        check_run_github_id: 987_654_321,
        check_name: "CI / tests".to_string(),
        check_status: "completed".to_string(),
        conclusion: conclusion.to_string(),
        state,
        check_url: "https://github.com/macro/app/runs/987654321".to_string(),
        completed_at: utc_datetime("2026-05-25T19:01:02Z"),
    }
}

#[test]
fn github_pr_status_changed_serializes_with_camel_case_fields_and_lowercase_enums() {
    let event = github_pr_status_changed();

    let value = serde_json::to_value(&event).unwrap();

    assert_eq!(
        value,
        serde_json::json!({
            "foreignEntityId": "11111111-1111-4111-8111-111111111111",
            "githubKey": "macro/app/pull/42",
            "owner": "macro",
            "repo": "app",
            "number": 42,
            "url": "https://github.com/macro/app/pull/42",
            "displayName": "macro/app#42",
            "title": "Add GitHub PR notifications",
            "status": "merged",
            "action": "closed",
            "previousStatus": "open",
            "senderGithubLogin": "octocat",
            "senderGithubUserId": "12345",
            "senderGithubAvatarUrl": "https://avatars.githubusercontent.com/u/12345?v=4",
            "headBranch": "feature/github-pr-notifications",
            "baseBranch": "main",
            "mergedAt": "2026-05-25T18:54:21Z"
        })
    );
}

#[test]
fn github_pr_status_changed_tagged_content_serializes_with_type_name() {
    let event = github_pr_status_changed();
    let foreign_entity_id = event.common.foreign_entity_id.to_string();

    let value = serde_json::to_value(notification_core::models::TaggedContent::new(event)).unwrap();

    assert_eq!(value["tag"], "github_pr_status_changed");
    assert_eq!(
        value["content"]["foreignEntityId"],
        serde_json::json!(foreign_entity_id)
    );
}

#[test]
fn github_pr_status_changed_formats_title_and_body() {
    let event = github_pr_status_changed();

    // The GitHub login names the actor even when a Macro sender id is present.
    let title = event
        .format_title(Some(uid("macro|pr.sender@macro.com")))
        .unwrap();
    let body = event.format_body(None).unwrap();

    assert_eq!(title, "octocat merged a pull request");
    assert_eq!(body, "macro/app#42: Add GitHub PR notifications");
}

#[test]
fn github_pr_status_changed_title_falls_back_to_display_name() {
    assert_eq!(
        GithubPrNotificationCommon::title_or_display_name(None, "macro/app#42"),
        "macro/app#42"
    );
    assert_eq!(
        GithubPrNotificationCommon::title_or_display_name(Some(String::new()), "macro/app#42"),
        "macro/app#42"
    );
    assert_eq!(
        GithubPrNotificationCommon::title_or_display_name(
            Some("Add GitHub PR notifications".to_string()),
            "macro/app#42"
        ),
        "Add GitHub PR notifications"
    );

    let mut event = github_pr_status_changed();
    event.common.title =
        GithubPrNotificationCommon::title_or_display_name(None, &event.common.display_name);

    assert_eq!(event.format_body(None).unwrap(), "macro/app#42");
}

#[test]
fn github_pr_status_changed_notif_event_deserializes_and_renders_in_app() {
    let expected = github_pr_status_changed();
    let value = serde_json::json!({
        "tag": "github_pr_status_changed",
        "content": serde_json::to_value(&expected).unwrap(),
    });

    let event: crate::NotifEvent = serde_json::from_value(value).unwrap();

    assert_eq!(
        event
            .format_title(Some(uid("macro|pr.sender@macro.com")))
            .unwrap(),
        "octocat merged a pull request"
    );
    assert_eq!(
        event.format_body(None).unwrap(),
        "macro/app#42: Add GitHub PR notifications"
    );

    let crate::NotifEvent::GithubPrStatusChanged(actual) = event else {
        panic!("expected github_pr_status_changed variant");
    };
    assert_eq!(actual, expected);
}

#[test]
fn github_pr_status_changed_deserializes_from_legacy_github_pr_event_tag() {
    let expected = github_pr_status_changed();
    let value = serde_json::json!({
        "tag": "github_pr_event",
        "content": serde_json::to_value(&expected).unwrap(),
    });

    let event: crate::NotifEvent = serde_json::from_value(value).unwrap();

    let crate::NotifEvent::GithubPrStatusChanged(actual) = event else {
        panic!("expected github_pr_status_changed variant");
    };
    assert_eq!(actual, expected);
}

#[test]
fn github_pr_check_run_serializes_with_camel_case_fields_and_lowercase_state() {
    let event = github_pr_check_run(GithubPrCheckRunState::Completed);

    let value = serde_json::to_value(&event).unwrap();

    assert_eq!(
        value,
        serde_json::json!({
            "foreignEntityId": "11111111-1111-4111-8111-111111111111",
            "githubKey": "macro/app/pull/42",
            "owner": "macro",
            "repo": "app",
            "number": 42,
            "url": "https://github.com/macro/app/pull/42",
            "displayName": "macro/app#42",
            "title": "Add GitHub PR notifications",
            "senderGithubLogin": "octocat",
            "senderGithubUserId": "12345",
            "senderGithubAvatarUrl": "https://avatars.githubusercontent.com/u/12345?v=4",
            "checkRunGithubId": 987654321,
            "checkName": "CI / tests",
            "checkStatus": "completed",
            "conclusion": "success",
            "state": "completed",
            "checkUrl": "https://github.com/macro/app/runs/987654321",
            "completedAt": "2026-05-25T19:01:02Z"
        })
    );
}

#[test]
fn github_pr_check_run_tagged_content_serializes_with_type_name() {
    let event = github_pr_check_run(GithubPrCheckRunState::Completed);
    let foreign_entity_id = event.common.foreign_entity_id.to_string();

    let value = serde_json::to_value(notification_core::models::TaggedContent::new(event)).unwrap();

    assert_eq!(value["tag"], "github_pr_check_run");
    assert_eq!(value["content"]["checkRunGithubId"], 987_654_321);
    assert_eq!(
        value["content"]["foreignEntityId"],
        serde_json::json!(foreign_entity_id)
    );
}

#[test]
fn github_pr_check_run_formats_title_and_body_by_state() {
    let completed = github_pr_check_run(GithubPrCheckRunState::Completed);
    let failed = github_pr_check_run(GithubPrCheckRunState::Failed);

    assert_eq!(
        completed
            .format_title(Some(uid("macro|ignored.sender@macro.com")))
            .unwrap(),
        "CI / tests completed on a pull request"
    );
    assert_eq!(
        failed.format_title(None).unwrap(),
        "CI / tests failed on a pull request"
    );
    assert_eq!(
        completed.format_body(None).unwrap(),
        "macro/app#42: Add GitHub PR notifications"
    );
}

#[test]
fn github_pr_check_run_notif_event_deserializes_and_renders_in_app() {
    let expected = github_pr_check_run(GithubPrCheckRunState::Failed);
    let value = serde_json::json!({
        "tag": "github_pr_check_run",
        "content": serde_json::to_value(&expected).unwrap(),
    });

    let event: crate::NotifEvent = serde_json::from_value(value).unwrap();

    assert_eq!(
        event.format_title(None).unwrap(),
        "CI / tests failed on a pull request"
    );
    assert_eq!(
        event.format_body(None).unwrap(),
        "macro/app#42: Add GitHub PR notifications"
    );

    let crate::NotifEvent::GithubPrCheckRun(actual) = event else {
        panic!("expected github_pr_check_run variant");
    };
    assert_eq!(actual, expected);
}

#[test]
fn github_review_requested_serializes_flat_and_formats() {
    let notification = GithubReviewRequested {
        common: github_pr_common(),
        requested_reviewer_github_login: Some("hubot".to_string()),
        requested_reviewer_github_user_id: Some("67890".to_string()),
    };

    let value = serde_json::to_value(&notification).unwrap();
    // The flattened common fields stay at the top level of the wire shape.
    assert_eq!(value["githubKey"], "macro/app/pull/42");
    assert_eq!(value["requestedReviewerGithubLogin"], "hubot");

    let tagged =
        serde_json::to_value(notification_core::models::TaggedContent::new(notification)).unwrap();
    assert_eq!(tagged["tag"], "github_review_requested");

    let notification: GithubReviewRequested =
        serde_json::from_value(tagged["content"].clone()).unwrap();
    assert_eq!(
        notification
            .format_title(Some(uid("macro|pr.sender@macro.com")))
            .unwrap(),
        "octocat requested your review"
    );
    assert_eq!(
        notification.format_body(None).unwrap(),
        "macro/app#42: Add GitHub PR notifications"
    );

    // Without a GitHub login the title stays actor-less; the Macro sender id
    // never substitutes for the GitHub identity.
    let no_login = GithubReviewRequested {
        common: GithubPrNotificationCommon {
            sender_github_login: None,
            ..github_pr_common()
        },
        ..notification
    };
    assert_eq!(
        no_login
            .format_title(Some(uid("macro|pr.sender@macro.com")))
            .unwrap(),
        "Your review was requested"
    );
}

#[test]
fn github_pr_comment_serializes_and_formats_with_snippet() {
    let notification = GithubPrComment {
        common: github_pr_common(),
        comment_kind: GithubPrCommentKind::Issue,
        comment_github_id: Some(555),
        comment_url: Some("https://github.com/macro/app/pull/42#issuecomment-555".to_string()),
        comment_snippet: "Looks good overall".to_string(),
    };

    let value = serde_json::to_value(&notification).unwrap();
    assert_eq!(value["commentKind"], "issue");
    assert_eq!(value["displayName"], "macro/app#42");

    assert_eq!(
        serde_json::to_value(notification_core::models::TaggedContent::new(
            notification.clone()
        ))
        .unwrap()["tag"],
        "github_pr_comment"
    );
    assert_eq!(
        notification
            .format_title(Some(uid("macro|pr.sender@macro.com")))
            .unwrap(),
        "octocat commented on a pull request"
    );
    assert_eq!(
        notification.format_body(None).unwrap(),
        "macro/app#42: Looks good overall"
    );

    let empty_snippet = GithubPrComment {
        comment_snippet: String::new(),
        ..notification
    };
    assert_eq!(
        empty_snippet.format_body(None).unwrap(),
        "macro/app#42: Add GitHub PR notifications"
    );
}

#[test]
fn github_pr_mention_serializes_and_formats() {
    let notification = GithubPrMention {
        common: github_pr_common(),
        location: GithubPrMentionLocation::ReviewComment,
        comment_github_id: Some(777),
        comment_url: Some("https://github.com/macro/app/pull/42#discussion_r777".to_string()),
        text_snippet: "@dev.user can you take a look?".to_string(),
    };

    let value = serde_json::to_value(&notification).unwrap();
    assert_eq!(value["location"], "review_comment");

    assert_eq!(
        serde_json::to_value(notification_core::models::TaggedContent::new(
            notification.clone()
        ))
        .unwrap()["tag"],
        "github_pr_mention"
    );
    assert_eq!(
        notification
            .format_title(Some(uid("macro|pr.sender@macro.com")))
            .unwrap(),
        "octocat mentioned you on a pull request"
    );
    assert_eq!(
        notification.format_body(None).unwrap(),
        "macro/app#42: @dev.user can you take a look?"
    );
}

#[test]
fn github_pr_review_serializes_and_formats_by_state() {
    let notification = GithubPrReview {
        common: github_pr_common(),
        review_github_id: Some(888),
        review_url: Some("https://github.com/macro/app/pull/42#pullrequestreview-888".to_string()),
        state: GithubPrReviewState::ChangesRequested,
        review_snippet: Some("Please add tests".to_string()),
    };

    let value = serde_json::to_value(&notification).unwrap();
    assert_eq!(value["state"], "changes_requested");

    assert_eq!(
        serde_json::to_value(notification_core::models::TaggedContent::new(
            notification.clone()
        ))
        .unwrap()["tag"],
        "github_pr_review"
    );
    assert_eq!(
        notification
            .format_title(Some(uid("macro|pr.sender@macro.com")))
            .unwrap(),
        "octocat requested changes on your pull request"
    );
    assert_eq!(
        notification.format_body(None).unwrap(),
        "macro/app#42: Please add tests"
    );

    let approved = GithubPrReview {
        state: GithubPrReviewState::Approved,
        review_snippet: None,
        ..notification
    };
    assert_eq!(
        approved.format_title(None).unwrap(),
        "octocat approved your pull request"
    );
    assert_eq!(
        approved.format_body(None).unwrap(),
        "macro/app#42: Add GitHub PR notifications"
    );
}

#[test]
fn github_snippet_trims_and_truncates_on_char_boundary() {
    assert_eq!(
        GithubPrNotificationCommon::snippet("  hello world  "),
        "hello world"
    );

    let long = "é".repeat(400);
    let snippet = GithubPrNotificationCommon::snippet(&long);
    assert_eq!(snippet.chars().count(), 281);
    assert!(snippet.ends_with('…'));
}

#[test]
fn channel_reply_title_uses_reply_sender_from_metadata() {
    let notification = ChannelReplyMetadata {
        thread_id: Uuid::nil().to_string(),
        message_id: Uuid::nil().to_string(),
        user_id: Some(uid("macro|reply.sender@macro.com")),
        sender_display_name: None,
        message_content: "hello".to_string(),
        has_attachments: false,
        thread_parent_sender_id: None,
        common: CommonChannelMetadata {
            channel_type: ChannelType::Team,
            channel_name: "AI Team".to_string(),
        },
        sender_profile_picture_url: None,
    };

    let title = notification
        .format_title(Some(uid("macro|wrong.sender@macro.com")))
        .unwrap();

    assert_eq!(title, "Reply from reply.sender");
}

fn bot_channel_message_send() -> ChannelMessageSendMetadata {
    ChannelMessageSendMetadata {
        sender: None,
        sender_display_name: Some("Helper Bot".to_string()),
        message_content: "hello".to_string(),
        message_id: Uuid::nil().to_string(),
        has_attachments: false,
        common: CommonChannelMetadata {
            channel_type: ChannelType::Team,
            channel_name: "AI Team".to_string(),
        },
        sender_profile_picture_url: None,
    }
}

#[test]
fn channel_message_send_title_falls_back_to_bot_display_name() {
    let notification = bot_channel_message_send();

    assert_eq!(
        notification.format_title(None).unwrap(),
        "Helper Bot <AI Team>"
    );

    let dm = ChannelMessageSendMetadata {
        common: CommonChannelMetadata {
            channel_type: ChannelType::DirectMessage,
            channel_name: String::new(),
        },
        ..bot_channel_message_send()
    };
    assert_eq!(dm.format_title(None).unwrap(), "Helper Bot");
}

#[test]
fn channel_message_send_title_errors_without_any_sender() {
    let notification = ChannelMessageSendMetadata {
        sender_display_name: None,
        ..bot_channel_message_send()
    };

    assert!(notification.format_title(None).is_err());
}

#[test]
fn channel_reply_title_falls_back_to_bot_display_name() {
    let notification = ChannelReplyMetadata {
        thread_id: Uuid::nil().to_string(),
        message_id: Uuid::nil().to_string(),
        user_id: None,
        sender_display_name: Some("Helper Bot".to_string()),
        message_content: "hello".to_string(),
        has_attachments: false,
        thread_parent_sender_id: None,
        common: CommonChannelMetadata {
            channel_type: ChannelType::Team,
            channel_name: "AI Team".to_string(),
        },
        sender_profile_picture_url: None,
    };

    let title = notification.format_title(None).unwrap();

    assert_eq!(title, "Reply from Helper Bot");
}

#[test]
fn channel_mention_title_falls_back_to_bot_display_name() {
    let notification = ChannelMentionMetadata {
        message_id: Uuid::nil().to_string(),
        message_content: "hello".to_string(),
        has_attachments: false,
        thread_id: None,
        sender_display_name: Some("Helper Bot".to_string()),
        common: CommonChannelMetadata {
            channel_type: ChannelType::Public,
            channel_name: "general".to_string(),
        },
        sender_profile_picture_url: None,
    };

    let title = notification.format_title(None).unwrap();

    assert_eq!(title, "Helper Bot mentioned you in #general");
}

#[test]
fn channel_message_body_renders_mentioned_agent_by_its_own_name() {
    let notification = ChannelMessageSendMetadata {
        sender: Some(uid("macro|teo@macro.com")),
        sender_display_name: None,
        message_content: r#"<m-user-mention>{"userId":"bot|00000000-0000-0000-0000-00000000c5c5","email":"Cursor","displayName":"Cursor"}</m-user-mention> push notifications resolve mentions wrong"#.to_string(),
        message_id: Uuid::nil().to_string(),
        has_attachments: false,
        common: CommonChannelMetadata {
            channel_type: ChannelType::Team,
            channel_name: "AI Team".to_string(),
        },
        sender_profile_picture_url: None,
    };

    assert_eq!(
        notification.format_body(None).unwrap(),
        "Cursor push notifications resolve mentions wrong"
    );
}

fn document_mention(sub_type: Option<NotificationDocumentSubType>) -> DocumentMentionMetadata {
    DocumentMentionMetadata {
        document_name: "Q3 plan".to_string(),
        owner: Owner::from_principal_str("macro|owner@macro.com").unwrap(),
        file_type: Some("md".to_string()),
        sub_type,
        channel: ChannelMentionMetadata {
            message_id: Uuid::nil().to_string(),
            message_content: "check this out".to_string(),
            has_attachments: false,
            thread_id: None,
            sender_display_name: None,
            common: CommonChannelMetadata {
                channel_type: ChannelType::Public,
                channel_name: "general".to_string(),
            },
            sender_profile_picture_url: None,
        },
    }
}

#[test]
fn document_mention_title_says_task_for_task_sub_type() {
    let task = document_mention(Some(NotificationDocumentSubType::Task));
    let doc = document_mention(None);

    assert_eq!(
        task.format_title(Some(uid("macro|sender@macro.com")))
            .unwrap(),
        "sender@macro.com sent a task"
    );
    assert_eq!(
        doc.format_title(Some(uid("macro|sender@macro.com")))
            .unwrap(),
        "sender@macro.com sent a document"
    );
}

#[test]
fn channel_message_send_legacy_json_deserializes_with_required_sender() {
    let legacy: ChannelMessageSendMetadata = serde_json::from_value(serde_json::json!({
        "sender": "macro|user@macro.com",
        "messageId": "m1",
        "messageContent": "hi",
        "channelType": "public",
        "channelName": "general"
    }))
    .unwrap();

    assert_eq!(legacy.sender, Some(uid("macro|user@macro.com")));
    assert_eq!(legacy.sender_display_name, None);
}

#[test]
fn channel_message_send_bot_json_serializes_explicit_null_sender_and_round_trips() {
    let bot = bot_channel_message_send();

    let value = serde_json::to_value(&bot).unwrap();

    // The sender key must be present (as null) rather than skipped: older
    // notification_service binaries permanently delete stored notifications
    // whose metadata fails to deserialize with a `missing field sender` error.
    assert!(value.get("sender").is_some_and(serde_json::Value::is_null));
    assert_eq!(value["senderDisplayName"], "Helper Bot");

    let event: crate::NotifEvent = serde_json::from_value(serde_json::json!({
        "tag": "channel_message_send",
        "content": value,
    }))
    .unwrap();
    let crate::NotifEvent::ChannelMessageSend(round_trip) = event else {
        panic!("expected channel_message_send variant");
    };
    assert_eq!(round_trip.sender, None);
    assert_eq!(
        round_trip.sender_display_name.as_deref(),
        Some("Helper Bot")
    );
}

#[test]
fn call_started_tagged_content_serializes_with_snake_case_type_name() {
    let event = CallStartedMetadata {
        channel_name: Some("general".to_string()),
        sender_profile_picture_url: Some("https://example.com/pic.png".to_string()),
    };

    let value = serde_json::to_value(notification_core::models::TaggedContent::new(event)).unwrap();

    assert_eq!(value["tag"], "call_started");
    assert_eq!(value["content"]["channel_name"], "general");
    assert_eq!(
        value["content"]["sender_profile_picture_url"],
        "https://example.com/pic.png"
    );
}

#[test]
fn call_started_notif_event_deserializes_and_renders_in_app() {
    let value = serde_json::json!({
        "tag": "call_started",
        "content": { "channel_name": "general" },
    });

    let event: crate::NotifEvent = serde_json::from_value(value).unwrap();

    assert_eq!(
        event
            .format_title(Some(uid("macro|caller@macro.com")))
            .unwrap(),
        "caller started a call"
    );
    assert_eq!(event.format_body(None).unwrap(), "general");

    let crate::NotifEvent::CallStarted(actual) = event else {
        panic!("expected call_started variant");
    };
    assert_eq!(actual.channel_name.as_deref(), Some("general"));
}

#[test]
fn call_started_deserializes_from_legacy_kebab_case_tag() {
    // Rows persisted before the rename used the kebab-case `call-started`.
    let value = serde_json::json!({
        "tag": "call-started",
        "content": { "channel_name": "general" },
    });

    let event: crate::NotifEvent = serde_json::from_value(value).unwrap();

    let crate::NotifEvent::CallStarted(actual) = event else {
        panic!("expected call_started variant from legacy tag");
    };
    assert_eq!(actual.channel_name.as_deref(), Some("general"));
}

#[test]
fn reminder_notif_event_round_trips_and_renders_without_a_sender() {
    let reminder_id = Uuid::parse_str("22222222-2222-4222-8222-222222222222").unwrap();
    let value = serde_json::json!({
        "tag": "reminder",
        "content": { "reminderId": reminder_id, "description": "Follow up on the contract" },
    });

    let event: crate::NotifEvent = serde_json::from_value(value.clone()).unwrap();

    // A reminder is self-set, so the dispatcher passes no sender. Formatting
    // must not depend on one.
    assert_eq!(
        event.format_title(None).unwrap(),
        "Reminder: Follow up on the contract"
    );
    assert_eq!(
        event.format_body(None).unwrap(),
        "Follow up on the contract"
    );

    let crate::NotifEvent::Reminder(actual) = event.clone() else {
        panic!("expected reminder variant");
    };
    assert_eq!(actual.reminder_id, reminder_id);
    assert_eq!(actual.description, "Follow up on the contract");

    assert_eq!(serde_json::to_value(&event).unwrap(), value);
}

#[test]
fn reminder_body_is_bounded_for_the_push_payload() {
    // Descriptions are allowed up to 2000 chars. Four-byte chars would make an
    // 8 KB body, over Apple's 4 KB payload limit, so the body is cut on a char
    // boundary rather than passed through whole.
    let metadata = ReminderMetadata {
        reminder_id: Uuid::parse_str("22222222-2222-4222-8222-222222222222").unwrap(),
        description: "🎉".repeat(2_000),
        scheduled_for: None,
    };

    let body = metadata.format_body(None).unwrap();

    assert_eq!(body.chars().count(), 513, "512 chars plus the ellipsis");
    assert!(body.ends_with('…'));
    assert!(body.len() < 4_096, "must fit inside the APNS payload limit");
}

fn new_email_metadata() -> NewEmailMetadata {
    NewEmailMetadata {
        sender: Some("Ada Lovelace".to_string()),
        to_email: "teo@macro.com".to_string(),
        thread_id: "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".to_string(),
        subject: "Quarterly plan".to_string(),
        snippet: "Here is the draft".to_string(),
    }
}

fn new_email_apns(metadata: &NewEmailMetadata) -> APNSPushNotification<PushNotificationData> {
    let entity = EntityType::EmailThread.with_entity_str(&metadata.thread_id);
    let notification_id = Uuid::parse_str("55555555-5555-4555-8555-555555555555").unwrap();
    metadata
        .as_apns(None, &entity, notification_id)
        .expect("new_email should build an APNS alert")
}

fn new_email_alert(metadata: &NewEmailMetadata) -> AlertDictionary {
    match new_email_apns(metadata).aps.alert {
        Some(Alert::Dictionary(alert)) => alert,
        other => panic!("expected dictionary alert, got {other:?}"),
    }
}

#[test]
fn new_email_title_prefers_sender() {
    assert_eq!(
        new_email_metadata().format_title(None).unwrap(),
        "Ada Lovelace"
    );
}

#[test]
fn new_email_apns_matches_gmail_layout() {
    let metadata = new_email_metadata();
    let alert = new_email_alert(&metadata);
    assert_eq!(alert.title.as_deref(), Some("Ada Lovelace"));
    assert_eq!(alert.subtitle.as_deref(), Some("Quarterly plan"));
    assert_eq!(alert.body.as_deref(), Some("Here is the draft"));

    let apns = new_email_apns(&metadata);
    assert_eq!(
        apns.aps.thread_id.as_deref(),
        Some(metadata.thread_id.as_str())
    );
    assert_eq!(
        apns.push_notification_data.notification_id,
        Uuid::parse_str("55555555-5555-4555-8555-555555555555").unwrap()
    );

    let json = serde_json::to_value(&apns).unwrap();
    assert_eq!(json["aps"]["alert"]["title"], "Ada Lovelace");
    assert_eq!(json["aps"]["alert"]["subtitle"], "Quarterly plan");
    assert_eq!(json["aps"]["alert"]["body"], "Here is the draft");
}

#[test]
fn new_email_apns_falls_back_to_subject_without_sender() {
    let mut metadata = new_email_metadata();
    metadata.sender = None;

    let alert = new_email_alert(&metadata);
    assert_eq!(alert.title.as_deref(), Some("Quarterly plan"));
    assert_eq!(alert.subtitle, None);
    assert_eq!(alert.body.as_deref(), Some("Here is the draft"));
}

#[test]
fn new_email_apns_treats_blank_sender_as_missing() {
    let mut metadata = new_email_metadata();
    metadata.sender = Some("   ".to_string());

    let alert = new_email_alert(&metadata);
    assert_eq!(alert.title.as_deref(), Some("Quarterly plan"));
    assert_eq!(alert.subtitle, None);
}

#[test]
fn new_email_apns_omits_blank_subject_subtitle() {
    let mut metadata = new_email_metadata();
    metadata.subject = "  ".to_string();

    let alert = new_email_alert(&metadata);
    assert_eq!(alert.title.as_deref(), Some("Ada Lovelace"));
    assert_eq!(alert.subtitle, None);
}

#[test]
fn new_email_collapse_key_is_per_thread() {
    let entity = EntityType::EmailThread.with_entity_str("ignored");
    let first = new_email_metadata();
    let mut second = first.clone();
    second.thread_id = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb".to_string();

    assert_ne!(
        first.collapse_key(&entity).into_hashed().into_inner(),
        second.collapse_key(&entity).into_hashed().into_inner()
    );
    assert_eq!(
        first.collapse_key(&entity).into_hashed().into_inner(),
        first.collapse_key(&entity).into_hashed().into_inner()
    );
}

/// A reminder metadata collapse key, hashed for comparison.
fn reminder_key(id: &str, scheduled_for: Option<DateTime<Utc>>) -> String {
    let entity = EntityType::Document.with_entity_str("doc-1");
    ReminderMetadata {
        reminder_id: Uuid::parse_str(id).unwrap(),
        description: "x".to_string(),
        scheduled_for,
    }
    .collapse_key(&entity)
    .into_hashed()
    .into_inner()
}

/// The 09:00 firing on the given August day, as a daily reminder would produce.
fn firing(day: u32) -> Option<DateTime<Utc>> {
    Some(utc_datetime(&format!("2026-08-{day:02}T09:00:00Z")))
}

#[test]
fn reminder_collapse_key_is_per_reminder_not_per_entity() {
    // Two reminders on the same document must not collapse into one alert.
    assert_ne!(
        reminder_key("22222222-2222-4222-8222-222222222222", None),
        reminder_key("33333333-3333-4333-8333-333333333333", None)
    );
}

#[test]
fn reminder_collapse_key_separates_two_firings_of_one_reminder() {
    // A daily reminder's occurrences share an id and a description, so without
    // the firing in the key Tuesday's alert would replace Monday's unread one.
    const ID: &str = "22222222-2222-4222-8222-222222222222";

    assert_ne!(reminder_key(ID, firing(3)), reminder_key(ID, firing(4)));
}

#[test]
fn reminder_collapse_key_is_stable_for_a_redelivered_firing() {
    // The behaviour the key existed for in the first place: sending the same
    // firing twice must replace the alert rather than stack a duplicate.
    const ID: &str = "22222222-2222-4222-8222-222222222222";

    assert_eq!(reminder_key(ID, firing(3)), reminder_key(ID, firing(3)));
}

#[test]
fn reminder_metadata_reads_back_without_a_firing() {
    // Notifications written before recurring dispatch have no `scheduledFor`,
    // and must still deserialize rather than breaking the inbox.
    let stored = serde_json::json!({
        "reminderId": "22222222-2222-4222-8222-222222222222",
        "description": "follow up",
    });

    let metadata: ReminderMetadata =
        serde_json::from_value(stored).expect("legacy metadata should deserialize");

    assert!(metadata.scheduled_for.is_none());
}

#[test]
fn notification_status_patch_decodes_notif_event_metadata() {
    use std::borrow::Cow;

    use {
        notification_core::models::PatchDelete, notification_core::models::UserNotificationRow,
        notification_core::models::websocket_notification_event::NotificationTopicEvent,
    };

    let user = uid("macro|recipient@example.com");
    let assigned_by = uid("macro|assigner@example.com");
    let row = UserNotificationRow {
        owner_id: user.clone(),
        notification_id: Uuid::nil(),
        notification_event_type: "task_assigned".to_string(),
        entity: EntityType::Document.with_entity_string("document-id".to_string()),
        sent: true,
        state: notification_core::models::NotificationState::Unseen,
        created_at: Utc::now(),
        viewed_at: None,
        updated_at: Utc::now(),
        deleted_at: None,
        notification_metadata: serde_json::json!({
            "taskId": "task-1",
            "taskName": "Test task",
            "assignedBy": assigned_by.as_ref(),
        }),
        sender_id: None,
    };
    let event = NotificationTopicEvent::NotificationStatusesUpdatedForUser {
        user,
        updates: vec![PatchDelete::Patch {
            diff: Cow::Owned(row),
        }],
    };

    let NotificationTopicEvent::NotificationStatusesUpdatedForUser { updates, .. } = event
        .deserialize_metadata::<crate::NotifEvent>()
        .expect("tagged status patch metadata decodes")
    else {
        panic!("expected user notification statuses event");
    };
    let PatchDelete::Patch { diff } = &updates[0] else {
        panic!("expected status patch");
    };
    let crate::NotifEvent::TaskAssigned(TaskAssignedMetadata {
        task_id,
        task_name,
        assigned_by: decoded_assigned_by,
        ..
    }) = &diff.notification_metadata
    else {
        panic!("expected task assigned metadata");
    };

    assert_eq!(task_id, "task-1");
    assert_eq!(task_name.as_deref(), Some("Test task"));
    assert_eq!(decoded_assigned_by, &assigned_by);
}

fn agent_session_ref() -> AgentSessionNotificationRef {
    AgentSessionNotificationRef {
        session_id: Uuid::parse_str("aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa").unwrap(),
        session_name: "Fix the flaky test".to_string(),
        bot_id: Uuid::parse_str("bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb").unwrap(),
        bot_name: "Macro Coder".to_string(),
        parent: Some(AgentSessionOriginParent {
            kind: "channel".to_string(),
            id: "cccccccc-cccc-4ccc-8ccc-cccccccccccc".to_string(),
        }),
        channel_id: Some(Uuid::parse_str("cccccccc-cccc-4ccc-8ccc-cccccccccccc").unwrap()),
        thread_id: Some(Uuid::parse_str("dddddddd-dddd-4ddd-8ddd-dddddddddddd").unwrap()),
        announcement_message_id: None,
    }
}

#[test]
fn agent_session_settled_serializes_flat_and_formats() {
    let metadata = AgentSessionSettledMetadata {
        session: agent_session_ref(),
        turn: 3,
        actor: Some(uid("macro|asker@example.com")),
        stop_reason: "end_turn".to_string(),
        excerpt: Some("  Done.\nAll   tests pass. ".to_string()),
    };

    let value = serde_json::to_value(&metadata).unwrap();
    assert_eq!(value["sessionId"], "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa");
    assert_eq!(value["botName"], "Macro Coder");
    assert_eq!(value["threadId"], "dddddddd-dddd-4ddd-8ddd-dddddddddddd");
    assert!(value.get("announcementMessageId").is_none());
    assert_eq!(value["turn"], 3);
    assert_eq!(value["actor"], "macro|asker@example.com");
    let parsed: AgentSessionSettledMetadata = serde_json::from_value(value).unwrap();
    assert_eq!(parsed, metadata);

    assert_eq!(metadata.format_title(None).unwrap(), "Macro Coder finished");
    assert_eq!(metadata.format_body(None).unwrap(), "Done. All tests pass.");

    let event: NotifEvent = serde_json::from_value(serde_json::json!({
        "tag": "agent_session_settled",
        "content": serde_json::to_value(&metadata).unwrap(),
    }))
    .unwrap();
    assert!(matches!(event, NotifEvent::AgentSessionSettled(_)));
}

#[test]
fn agent_session_settled_without_prose_falls_back_to_the_session_name() {
    let metadata = AgentSessionSettledMetadata {
        session: agent_session_ref(),
        turn: 0,
        actor: None,
        stop_reason: "end_turn".to_string(),
        excerpt: Some("   ".to_string()),
    };
    assert_eq!(metadata.format_body(None).unwrap(), "Fix the flaky test");
}

#[test]
fn agent_session_settled_push_groups_with_the_thread_and_collapses_per_session() {
    let metadata = AgentSessionSettledMetadata {
        session: agent_session_ref(),
        turn: 0,
        actor: None,
        stop_reason: "end_turn".to_string(),
        excerpt: Some("Done.".to_string()),
    };
    let entity = EntityType::Channel.with_entity_str("cccccccc-cccc-4ccc-8ccc-cccccccccccc");
    let notification_id = Uuid::parse_str("eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee").unwrap();

    let apns = metadata.as_apns(None, &entity, notification_id).unwrap();
    assert_eq!(
        apns.aps.thread_id.as_deref(),
        Some("dddddddd-dddd-4ddd-8ddd-dddddddddddd")
    );
    assert!(apns.aps.interruption_level.is_none());
    assert!(matches!(
        apns.aps.alert,
        Some(Alert::Dictionary(AlertDictionary { title: Some(ref title), body: Some(ref body), .. }))
            if title == "Macro Coder finished" && body == "Done."
    ));
    assert_eq!(apns.push_notification_data.notification_id, notification_id);

    let next_turn = AgentSessionSettledMetadata {
        turn: 1,
        ..metadata.clone()
    };
    assert_eq!(
        metadata.collapse_key(&entity).into_hashed().as_ref(),
        next_turn.collapse_key(&entity).into_hashed().as_ref(),
        "one alert per session"
    );
}

#[test]
fn agent_session_waiting_for_input_is_time_sensitive() {
    let metadata = AgentSessionWaitingForInputMetadata {
        session: agent_session_ref(),
        turn: 2,
        question: "Which database should I migrate first?".to_string(),
    };
    let entity = EntityType::Channel.with_entity_str("cccccccc-cccc-4ccc-8ccc-cccccccccccc");

    assert_eq!(
        metadata.format_title(None).unwrap(),
        "Macro Coder needs an answer"
    );
    assert_eq!(
        metadata.format_body(None).unwrap(),
        "Which database should I migrate first?"
    );
    let apns = metadata.as_apns(None, &entity, Uuid::nil()).unwrap();
    assert!(matches!(
        apns.aps.interruption_level,
        Some(InterruptionLevel::TimeSensitive)
    ));
}

#[test]
fn agent_session_mentioned_names_the_author_and_collapses_per_prompt() {
    let metadata = AgentSessionMentionedMetadata {
        session: agent_session_ref(),
        mentioned_by: Some(uid("macro|wolf@macro.com")),
        action_id: Uuid::parse_str("ffffffff-ffff-4fff-8fff-ffffffffffff").unwrap(),
    };
    let entity = EntityType::Channel.with_entity_str("cccccccc-cccc-4ccc-8ccc-cccccccccccc");

    assert_eq!(
        metadata.format_title(None).unwrap(),
        "wolf mentioned you in Fix the flaky test"
    );
    let anonymous = AgentSessionMentionedMetadata {
        mentioned_by: None,
        ..metadata.clone()
    };
    assert_eq!(
        anonymous.format_title(None).unwrap(),
        "You were mentioned in Fix the flaky test"
    );

    let other_prompt = AgentSessionMentionedMetadata {
        action_id: Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap(),
        ..metadata.clone()
    };
    assert_ne!(
        metadata.collapse_key(&entity).into_hashed().as_ref(),
        other_prompt.collapse_key(&entity).into_hashed().as_ref(),
        "each prompt that names you is its own alert"
    );
}

#[test]
fn agent_excerpt_flattens_whitespace_and_truncates() {
    assert_eq!(agent_excerpt("a\n\n  b\tc"), "a b c");
    let long = "x".repeat(400);
    let excerpt = agent_excerpt(&long);
    assert_eq!(excerpt.chars().count(), AGENT_EXCERPT_MAX_CHARS);
    assert!(excerpt.ends_with('…'));
}

#[test]
fn agent_session_alerts_show_mentions_by_name() {
    let settled = AgentSessionSettledMetadata {
        session: agent_session_ref(),
        turn: 0,
        actor: None,
        stop_reason: "end_turn".to_string(),
        excerpt: Some(
            r#"The most recent one was <m-user-mention>{"userId":"macro|user@example.com","email":"user@example.com"}</m-user-mention>, posted in <m-document-mention>{"documentId":"0195c94f-3b0c-79f0-8558-e5e509ac9dd8","documentName":"the request","blockName":"channel","blockParams":{}}</m-document-mention>; it returns Option<String>."#
                .to_string(),
        ),
    };
    assert_eq!(
        settled.format_body(None).unwrap(),
        "The most recent one was user@example.com, posted in the request; it returns Option<String>."
    );

    let waiting = AgentSessionWaitingForInputMetadata {
        session: agent_session_ref(),
        turn: 0,
        question: r#"Should I ask <m-user-mention>{"userId":"macro|user@example.com","email":"user@example.com"}</m-user-mention>?"#.to_string(),
    };
    assert_eq!(
        waiting.format_body(None).unwrap(),
        "Should I ask user@example.com?"
    );
}

#[test]
fn alerts_show_nameless_mentions_as_their_kind() {
    // Agents leave documentName empty or omit it; the app fills in live names.
    let settled = AgentSessionSettledMetadata {
        session: agent_session_ref(),
        turn: 0,
        actor: None,
        stop_reason: "end_turn".to_string(),
        excerpt: Some(
            r#"The most recent one is <m-document-mention>{"documentId":"0195c94f-3b0c-79f0-8558-e5e509ac9dd8","documentName":"","blockName":"channel","blockParams":{"channel_message_id":"0195c94f-3b0c-79f0-8558-e5e509ac9dd9"}}</m-document-mention>, about <m-document-mention>{"documentId":"0195c94f-3b0c-79f0-8558-e5e509ac9dda","blockName":"task","blockParams":{}}</m-document-mention>."#
                .to_string(),
        ),
    };
    assert_eq!(
        settled.format_body(None).unwrap(),
        "The most recent one is <message>, about <task>."
    );

    let channel = ChannelMessageSendMetadata {
        message_content: r#"I made <m-document-mention>{"documentId":"d1","documentName":"","blockName":"md","blockParams":{}}</m-document-mention> from <m-document-mention>{"documentId":"d2","documentName":"","blockName":"database","blockParams":{}}</m-document-mention>."#.to_string(),
        ..bot_channel_message_send()
    };
    assert_eq!(
        channel.format_body(None).unwrap(),
        "I made <document> from <database>."
    );
}

#[test]
fn agent_session_settled_with_only_hidden_tags_falls_back_to_the_session_name() {
    let metadata = AgentSessionSettledMetadata {
        session: agent_session_ref(),
        turn: 0,
        actor: None,
        stop_reason: "end_turn".to_string(),
        excerpt: Some(r#"<m-await>{"text":"thinking"}</m-await>"#.to_string()),
    };
    assert_eq!(metadata.format_body(None).unwrap(), "Fix the flaky test");
}

#[test]
fn calendar_email_reminder_escapes_content_and_limits_each_distinct_alarm() {
    use notification_core::models::NotificationExtEmail;
    let metadata = CalendarEventReminderMetadata {
        event_id: Uuid::now_v7(),
        occurrence_key: "one".into(),
        title: "<img src=x> & Planning\r\nMeeting".into(),
        starts_at: None,
        ends_at: None,
        start_date: Some(chrono::NaiveDate::from_ymd_opt(2026, 10, 5).unwrap()),
        time_zone: Some("UTC".into()),
        minutes_before: 10,
    };
    let email = metadata.format_email();
    assert!(!email.body.contains("<img"));
    assert!(email.body.contains("&lt;img"));
    assert!(!email.subject.contains(['\r', '\n']));
    assert!(email.body.contains("All day"));
    let first = metadata.rate_limit_key();
    let mut second = metadata.clone();
    second.minutes_before = 5;
    assert_ne!(first.as_bytes(), second.rate_limit_key().as_bytes());
}

#[test]
fn routine_run_finished_names_the_routine_and_its_outcome() {
    let failed = RoutineRunFinishedMetadata {
        routine_id: Uuid::nil(),
        routine_name: "Morning brief".to_string(),
        outcome: RoutineRunOutcome::Failed,
        apps_to_connect: Vec::new(),
    };
    let succeeded = RoutineRunFinishedMetadata {
        outcome: RoutineRunOutcome::Succeeded,
        ..failed.clone()
    };

    let value = serde_json::to_value(&failed).unwrap();
    assert_eq!(value["routineId"], "00000000-0000-0000-0000-000000000000");
    assert_eq!(value["routineName"], "Morning brief");
    assert_eq!(value["outcome"], "failed");
    assert_eq!(failed.format_title(None).unwrap(), "Morning brief failed");
    assert_eq!(
        succeeded.format_title(None).unwrap(),
        "Morning brief finished"
    );

    let event: NotifEvent = serde_json::from_value(serde_json::json!({
        "tag": "routine_run_finished",
        "content": value,
    }))
    .unwrap();
    assert!(matches!(event, NotifEvent::RoutineRunFinished(_)));
    assert!(value.get("appsToConnect").is_none());
}

#[test]
fn a_routine_run_refused_for_a_disconnected_app_says_which_to_reconnect() {
    let one = RoutineRunFinishedMetadata {
        routine_id: Uuid::nil(),
        routine_name: "Morning brief".to_string(),
        outcome: RoutineRunOutcome::Failed,
        apps_to_connect: vec!["Linear".to_string()],
    };
    let several = RoutineRunFinishedMetadata {
        apps_to_connect: vec!["Linear".into(), "Notion".into(), "Slack".into()],
        ..one.clone()
    };

    assert_eq!(one.format_title(None).unwrap(), "Morning brief failed");
    assert_eq!(
        one.format_body(None).unwrap(),
        "It needs Linear connected to run. Reconnect it."
    );
    assert_eq!(
        several.format_body(None).unwrap(),
        "It needs Linear, Notion and Slack connected to run. Reconnect them."
    );
    assert_eq!(
        serde_json::to_value(&one).unwrap()["appsToConnect"],
        serde_json::json!(["Linear"])
    );
    // Payloads stored before the field existed still read.
    let stored: RoutineRunFinishedMetadata = serde_json::from_value(serde_json::json!({
        "routineId": Uuid::nil(),
        "routineName": "Morning brief",
        "outcome": "failed",
    }))
    .unwrap();
    assert!(stored.apps_to_connect.is_empty());
}

#[test]
fn agent_sign_in_expiry_serializes_with_the_agent_and_the_computer() {
    let expiring = AgentSignInExpiryMetadata {
        agent: AgentProvider::Claude,
        harness_id: Uuid::nil(),
        computer_name: "Build box".to_string(),
        stage: AgentSignInExpiryStage::ExpiresSoon,
        expires_at: Some(utc_datetime("2026-11-20T12:00:00Z")),
    };

    assert_eq!(
        serde_json::to_value(&expiring).unwrap(),
        serde_json::json!({
            "agent": "claude",
            "harnessId": "00000000-0000-0000-0000-000000000000",
            "computerName": "Build box",
            "stage": "expires_soon",
            "expiresAt": "2026-11-20T12:00:00Z",
        })
    );

    let event: NotifEvent = serde_json::from_value(serde_json::json!({
        "tag": "agent_sign_in_expiry",
        "content": {
            "agent": "claude",
            "harnessId": "00000000-0000-0000-0000-000000000000",
            "computerName": "Build box",
            "stage": "expired",
            "expiresAt": null,
        },
    }))
    .unwrap();
    let NotifEvent::AgentSignInExpiry(metadata) = event else {
        panic!("expected an agent sign-in expiry, got {event:?}");
    };
    assert_eq!(
        metadata,
        AgentSignInExpiryMetadata {
            agent: AgentProvider::Claude,
            harness_id: Uuid::nil(),
            computer_name: "Build box".to_string(),
            stage: AgentSignInExpiryStage::Expired,
            expires_at: None,
        }
    );
}

#[test]
fn agent_sign_in_expiry_titles_name_the_agent_the_computer_and_the_stage() {
    let expires_soon = AgentSignInExpiryMetadata {
        agent: AgentProvider::Claude,
        harness_id: Uuid::nil(),
        computer_name: "Build box".to_string(),
        stage: AgentSignInExpiryStage::ExpiresSoon,
        expires_at: Some(utc_datetime("2026-11-20T12:00:00Z")),
    };
    let expires_today = AgentSignInExpiryMetadata {
        agent: AgentProvider::Claude,
        harness_id: Uuid::nil(),
        computer_name: "Build box".to_string(),
        stage: AgentSignInExpiryStage::ExpiresToday,
        expires_at: Some(utc_datetime("2026-11-20T12:00:00Z")),
    };
    let expired = AgentSignInExpiryMetadata {
        agent: AgentProvider::Claude,
        harness_id: Uuid::nil(),
        computer_name: "Build box".to_string(),
        stage: AgentSignInExpiryStage::Expired,
        expires_at: None,
    };

    assert_eq!(
        expires_soon.format_title(None).unwrap(),
        "Claude sign-in on Build box expires soon"
    );
    assert_eq!(
        expires_today.format_title(None).unwrap(),
        "Claude sign-in on Build box expires today"
    );
    assert_eq!(
        expired.format_title(None).unwrap(),
        "Claude sign-in on Build box expired"
    );
}

#[test]
fn computer_setup_serializes_with_the_computer_and_the_outcome() {
    let failed = ComputerSetupMetadata {
        computer_id: Uuid::from_u128(1),
        harness_id: None,
        computer_name: "Build box".to_string(),
        agent: None,
        outcome: ComputerSetupOutcome::Failed {
            failure_reason: "The computer kept crashing.".to_string(),
            released: false,
        },
    };

    assert_eq!(
        serde_json::to_value(&failed).unwrap(),
        serde_json::json!({
            "computerId": "00000000-0000-0000-0000-000000000001",
            "harnessId": null,
            "computerName": "Build box",
            "outcome": {
                "kind": "failed",
                "failureReason": "The computer kept crashing.",
            },
        })
    );

    let event: NotifEvent = serde_json::from_value(serde_json::json!({
        "tag": "computer_setup",
        "content": {
            "computerId": "00000000-0000-0000-0000-000000000001",
            "harnessId": "00000000-0000-0000-0000-000000000002",
            "computerName": "Build box",
            "outcome": { "kind": "ready" },
        },
    }))
    .unwrap();
    let NotifEvent::ComputerSetup(metadata) = event else {
        panic!("expected a computer setup notice, got {event:?}");
    };
    assert_eq!(
        metadata,
        ComputerSetupMetadata {
            computer_id: Uuid::from_u128(1),
            harness_id: Some(Uuid::from_u128(2)),
            computer_name: "Build box".to_string(),
            agent: None,
            outcome: ComputerSetupOutcome::Ready,
        }
    );
}

#[test]
fn computer_setup_titles_say_ready_or_name_the_computer_and_why_it_failed() {
    let ready = ComputerSetupMetadata {
        computer_id: Uuid::nil(),
        harness_id: Some(Uuid::nil()),
        computer_name: "Build box".to_string(),
        agent: None,
        outcome: ComputerSetupOutcome::Ready,
    };
    let failed = ComputerSetupMetadata {
        computer_id: Uuid::nil(),
        harness_id: None,
        computer_name: "Build box".to_string(),
        agent: None,
        outcome: ComputerSetupOutcome::Failed {
            failure_reason: "The computer couldn't be created on the host.".to_string(),
            released: false,
        },
    };

    assert_eq!(
        ready.format_title(None).unwrap(),
        "Your computer is ready: connect your AI and finish setup"
    );
    assert_eq!(
        ready.format_body(None).unwrap(),
        "Build box is up. Bring your AI, then create an agent on it."
    );
    assert_eq!(
        failed.format_title(None).unwrap(),
        "Build box could not be set up"
    );
    assert_eq!(
        failed.format_body(None).unwrap(),
        "The computer couldn't be created on the host. Retry from the setup flow."
    );
}

#[test]
fn an_agent_teammates_computer_setup_names_the_agent() {
    let ready = ComputerSetupMetadata {
        computer_id: Uuid::from_u128(1),
        harness_id: Some(Uuid::from_u128(2)),
        computer_name: "Ada".to_string(),
        agent: Some(ComputerSetupAgent {
            user_id: "macro|ada@agents.macro.invalid".to_string(),
            name: "Ada".to_string(),
        }),
        outcome: ComputerSetupOutcome::Ready,
    };
    let failed = ComputerSetupMetadata {
        harness_id: None,
        outcome: ComputerSetupOutcome::Failed {
            failure_reason: "The computer couldn't be created on the host.".to_string(),
            released: false,
        },
        ..ready.clone()
    };

    assert_eq!(
        serde_json::to_value(&ready).unwrap(),
        serde_json::json!({
            "computerId": "00000000-0000-0000-0000-000000000001",
            "harnessId": "00000000-0000-0000-0000-000000000002",
            "computerName": "Ada",
            "agent": { "userId": "macro|ada@agents.macro.invalid", "name": "Ada" },
            "outcome": { "kind": "ready" },
        })
    );
    assert_eq!(ready.format_title(None).unwrap(), "Ada is ready");
    assert_eq!(
        ready.format_body(None).unwrap(),
        "Message Ada to get started."
    );
    assert_eq!(failed.format_title(None).unwrap(), "Ada couldn't be set up");
    assert_eq!(
        failed.format_body(None).unwrap(),
        "The computer couldn't be created on the host. Retry from Ada's row in Members."
    );
}

#[test]
fn pings_push_who_sent_them_what_about_and_the_senders_words() {
    let metadata = PingMetadata {
        body: "All 3 services are live.".to_string(),
        entity_name: Some("Deploy plan".to_string()),
        agent: Some(PingAgent {
            id: Uuid::nil(),
            name: "Macro".to_string(),
            avatar_url: Some("https://example.com/macro.png".to_string()),
        }),
        message: None,
    };
    let entity = EntityType::Document.with_entity_str("doc-1");

    let value = serde_json::to_value(NotifEvent::Ping(metadata.clone())).unwrap();
    assert_eq!(
        value,
        serde_json::json!({
            "tag": "ping",
            "content": {
                "body": "All 3 services are live.",
                "entityName": "Deploy plan",
                "agent": {
                    "id": "00000000-0000-0000-0000-000000000000",
                    "name": "Macro",
                    "avatarUrl": "https://example.com/macro.png",
                },
            },
        })
    );
    let event: NotifEvent = serde_json::from_value(value).unwrap();
    assert!(matches!(event, NotifEvent::Ping(decoded) if decoded == metadata));

    // One line, as a digest shows it.
    assert_eq!(
        metadata.format_title(None).unwrap(),
        "Macro pinged you — Deploy plan"
    );
    let apns = metadata.as_apns(None, &entity, Uuid::nil()).unwrap();
    let Some(Alert::Dictionary(alert)) = apns.aps.alert else {
        panic!("pings push an alert");
    };
    assert_eq!(alert.title.as_deref(), Some("Macro pinged you"));
    assert_eq!(alert.subtitle.as_deref(), Some("Deploy plan"));
    assert_eq!(alert.body.as_deref(), Some("All 3 services are live."));
    assert_eq!(
        apns.push_notification_data
            .sender_profile_picture_url
            .as_deref(),
        Some("https://example.com/macro.png")
    );

    let other_words = PingMetadata {
        body: "One service failed.".to_string(),
        ..metadata.clone()
    };
    assert_ne!(
        metadata.collapse_key(&entity).into_hashed().into_inner(),
        other_words.collapse_key(&entity).into_hashed().into_inner()
    );
}

#[test]
fn a_ping_names_its_sender_and_leaves_out_a_name_it_does_not_have() {
    let from_a_person = PingMetadata {
        body: "Can you look?".to_string(),
        entity_name: None,
        agent: None,
        message: None,
    };
    let sender = MacroUserIdStr::parse_from_str("macro|ada@example.com").unwrap();
    assert_eq!(
        from_a_person.format_title(Some(sender.clone())).unwrap(),
        "ada pinged you"
    );
    assert_eq!(
        from_a_person.format_title(None).unwrap(),
        "You pinged yourself"
    );

    let entity = EntityType::Document.with_entity_str("doc-1");
    let apns = from_a_person
        .as_apns(Some(sender), &entity, Uuid::nil())
        .unwrap();
    let Some(Alert::Dictionary(alert)) = apns.aps.alert else {
        panic!("pings push an alert");
    };
    assert_eq!(alert.subtitle, None);
    assert_eq!(alert.body.as_deref(), Some("Can you look?"));
}

#[test]
fn a_ping_about_a_channel_message_opens_at_the_message() {
    let message_id = Uuid::from_u128(2);
    let thread_id = Uuid::from_u128(3);
    let metadata = PingMetadata {
        body: "Needs an answer".to_string(),
        entity_name: Some("#eng".to_string()),
        agent: None,
        message: Some(PingMessage {
            message_id,
            thread_id: Some(thread_id),
        }),
    };
    let channel_id = Uuid::from_u128(1).to_string();
    let channel = EntityType::Channel.with_entity_str(&channel_id);

    let value = serde_json::to_value(NotifEvent::Ping(metadata.clone())).unwrap();
    assert_eq!(
        value["content"]["message"],
        serde_json::json!({
            "messageId": message_id.to_string(),
            "threadId": thread_id.to_string(),
        })
    );
    let event: NotifEvent = serde_json::from_value(value).unwrap();
    assert!(matches!(event, NotifEvent::Ping(decoded) if decoded == metadata));

    let apns = metadata.as_apns(None, &channel, Uuid::nil()).unwrap();
    let Some(Alert::Dictionary(alert)) = &apns.aps.alert else {
        panic!("pings push an alert");
    };
    assert_eq!(alert.subtitle.as_deref(), Some("#eng"));
    assert_eq!(
        serde_json::to_value(apns).unwrap()["navigation"],
        serde_json::json!({
            "type": "channel",
            "channelId": channel_id,
            "messageId": message_id.to_string(),
            "threadId": thread_id.to_string(),
        })
    );

    let other_message = PingMetadata {
        message: Some(PingMessage {
            message_id: Uuid::from_u128(4),
            thread_id: None,
        }),
        ..metadata.clone()
    };
    assert_ne!(
        metadata.collapse_key(&channel).into_hashed().into_inner(),
        other_message
            .collapse_key(&channel)
            .into_hashed()
            .into_inner()
    );
}

#[test]
fn a_crm_email_sharing_notice_names_no_company_or_person() {
    let notice = CrmEmailSharingChangedMetadata {
        team_id: uuid::Uuid::nil(),
        reason: CrmEmailSharingChangeReason::CompaniesMerged,
        trashed_companies: None,
        trashed_contacts: None,
    };
    assert_eq!(
        notice.format_title(None).unwrap(),
        "Your CRM email sharing changed"
    );
    assert_eq!(
        notice.format_body(None).unwrap(),
        "Companies your sharing rules named were merged, so your rules were updated. Review them in CRM settings."
    );
    assert_eq!(
        serde_json::to_value(&notice).unwrap(),
        serde_json::json!({"teamId": "00000000-0000-0000-0000-000000000000", "reason": "companies_merged"})
    );

    let people = CrmEmailSharingChangedMetadata {
        team_id: uuid::Uuid::nil(),
        reason: CrmEmailSharingChangeReason::ContactsMerged,
        trashed_companies: None,
        trashed_contacts: None,
    };
    assert_eq!(
        people.format_title(None).unwrap(),
        "Your CRM email sharing changed"
    );
    assert_eq!(
        people.format_body(None).unwrap(),
        "People your sharing rules named were merged, so your rules were updated. Review them in CRM settings."
    );
    assert_eq!(
        serde_json::to_value(&people).unwrap()["reason"],
        "contacts_merged"
    );

    let stopped = CrmEmailSharingChangedMetadata {
        team_id: uuid::Uuid::nil(),
        reason: CrmEmailSharingChangeReason::StoppedByAdmin,
        trashed_companies: None,
        trashed_contacts: None,
    };
    assert_eq!(
        stopped.format_body(None).unwrap(),
        "A team admin stopped sharing your email with CRM. You can share it again in CRM settings."
    );
    assert_eq!(
        serde_json::to_value(&stopped).unwrap(),
        serde_json::json!({ "teamId": uuid::Uuid::nil(), "reason": "stopped_by_admin" })
    );
}

#[test]
fn an_admin_stop_says_how_many_records_went_to_the_trash() {
    let stopped = |companies, contacts| CrmEmailSharingChangedMetadata {
        team_id: uuid::Uuid::nil(),
        reason: CrmEmailSharingChangeReason::StoppedByAdmin,
        trashed_companies: Some(companies),
        trashed_contacts: Some(contacts),
    };
    let body = |companies, contacts| stopped(companies, contacts).format_body(None).unwrap();
    assert_eq!(
        body(2, 5),
        "A team admin stopped sharing your email with CRM and moved the 2 companies and 5 people only your mailbox added to the Trash, where admins can restore them. You can share it again in CRM settings."
    );
    assert!(body(1, 0).contains(" moved the 1 company only your mailbox added "));
    assert!(body(0, 1).contains(" moved the 1 person only your mailbox added "));
    assert_eq!(
        body(0, 0),
        "A team admin stopped sharing your email with CRM. You can share it again in CRM settings."
    );
    assert_eq!(
        serde_json::to_value(stopped(2, 5)).unwrap(),
        serde_json::json!({
            "teamId": uuid::Uuid::nil(),
            "reason": "stopped_by_admin",
            "trashedCompanies": 2,
            "trashedContacts": 5,
        })
    );
    // Notices stored before the counts existed still read.
    let stored: CrmEmailSharingChangedMetadata = serde_json::from_value(
        serde_json::json!({ "teamId": uuid::Uuid::nil(), "reason": "stopped_by_admin" }),
    )
    .unwrap();
    assert_eq!(stored.trashed_companies, None);
}

/// A reply's leading quote of the message it answers, as the composer writes it.
const REPLY_TARGET: &str = r#"<m-reply-target>{"parent":{"type":"channel","id":"c1"},"targetMessageId":"m1","targetThreadId":"m1","displayText":"Is a > b?","senderId":"macro|someone@example.com"}</m-reply-target>"#;

fn channel_reply(message_content: &str, has_attachments: bool) -> ChannelReplyMetadata {
    ChannelReplyMetadata {
        thread_id: Uuid::nil().to_string(),
        message_id: Uuid::nil().to_string(),
        user_id: Some(uid("macro|reply.sender@macro.com")),
        sender_display_name: None,
        message_content: message_content.to_string(),
        has_attachments,
        thread_parent_sender_id: None,
        common: CommonChannelMetadata {
            channel_type: ChannelType::Team,
            channel_name: "AI Team".to_string(),
        },
        sender_profile_picture_url: None,
    }
}

fn channel_mention(message_content: &str, has_attachments: bool) -> ChannelMentionMetadata {
    ChannelMentionMetadata {
        message_id: Uuid::nil().to_string(),
        message_content: message_content.to_string(),
        has_attachments,
        thread_id: None,
        sender_display_name: None,
        common: CommonChannelMetadata {
            channel_type: ChannelType::Team,
            channel_name: "AI Team".to_string(),
        },
        sender_profile_picture_url: None,
    }
}

/// The notification as the ingress queue and the database hand it back.
fn stored(event: NotifEvent) -> NotifEvent {
    serde_json::from_value(serde_json::to_value(event).unwrap()).unwrap()
}

#[test]
fn channel_reply_body_leaves_out_the_quoted_message() {
    let reply = NotifEvent::ChannelMessageReply(channel_reply(
        &format!("{REPLY_TARGET}\n\nOn it, rolling back now"),
        false,
    ));

    assert_eq!(reply.format_body(None).unwrap(), "On it, rolling back now");

    let mention =
        NotifEvent::ChannelMention(channel_mention(&format!("{REPLY_TARGET}\n\nOn it"), false));
    assert_eq!(mention.format_body(None).unwrap(), "On it");
}

#[test]
fn channel_message_without_reply_quotes_keeps_the_rest() {
    assert_eq!(
        channel_message_without_reply_quotes(&format!("{REPLY_TARGET}\n\nIs x < y? **On it**"))
            .as_deref(),
        Some("Is x < y? **On it**")
    );
    assert_eq!(
        channel_message_without_reply_quotes(&format!("{REPLY_TARGET}\n\n")),
        None
    );
    assert_eq!(channel_message_without_reply_quotes("  "), None);
}

#[test]
fn channel_message_of_only_an_attachment_says_so_once_stored() {
    let mut send = bot_channel_message_send();
    send.message_content = String::new();
    send.has_attachments = true;
    let events = [
        NotifEvent::ChannelMessageSend(send),
        NotifEvent::ChannelMessageReply(channel_reply("", true)),
        // A reply whose only text is its quote of the message it answers.
        NotifEvent::ChannelMessageReply(channel_reply(&format!("{REPLY_TARGET}\n\n"), true)),
        NotifEvent::ChannelMention(channel_mention("", true)),
    ];

    for event in events {
        assert_eq!(
            stored(event).format_body(None).unwrap(),
            "Sent an attachment"
        );
    }
}

#[test]
fn channel_message_with_text_and_an_attachment_shows_the_text() {
    let reply = NotifEvent::ChannelMessageReply(channel_reply("Here's the screenshot", true));

    assert_eq!(
        stored(reply).format_body(None).unwrap(),
        "Here's the screenshot"
    );
}

#[test]
fn channel_notifications_stored_without_attachment_flag_read_as_none() {
    let event: NotifEvent = serde_json::from_value(serde_json::json!({
        "tag": "channel_message_reply",
        "content": {
            "threadId": "t1",
            "messageId": "m1",
            "userId": "macro|reply.sender@macro.com",
            "messageContent": "hello",
            "channelType": "team",
            "channelName": "AI Team",
        },
    }))
    .unwrap();

    let NotifEvent::ChannelMessageReply(reply) = event else {
        panic!("expected a channel reply, got {event:?}");
    };
    assert!(!reply.has_attachments);
}

#[test]
fn whatsapp_messages_follow_the_whatsapp_on_mobile_setting() {
    let message = ExternalChatMessageMetadata {
        provider: entity_kind::ExternalChatProvider::WhatsApp,
        chat_name: "Family".into(),
        message_id: Uuid::nil(),
    };
    assert_eq!(
        message.mobile_push_preference(),
        Some(MobilePushPreference::WhatsappMobileNotification)
    );
    assert_eq!(
        MobilePushPreference::WhatsappMobileNotification.type_name(),
        "whatsapp-mobile-notification"
    );
}

#[test]
fn team_member_joined_push_identifies_the_join_and_uses_the_authenticated_lookup() {
    let team_id = Uuid::from_u128(1);
    let notification_id = Uuid::from_u128(2);
    let team = EntityType::Team.with_entity_string(team_id.to_string());
    let metadata = TeamMemberJoinedMetadata {
        team_id,
        team_name: "Engineering".to_string(),
        member_id: MacroUserIdStr::try_from_email("new-member@example.com").unwrap(),
        member_name: Some("New Teammate".to_string()),
        join_method: TeamMemberJoinMethod::DomainAutoJoin,
    };
    let push = metadata.as_apns(None, &team, notification_id).unwrap();

    assert_eq!(push.push_notification_data.notification_id, notification_id);
    assert!(push.push_notification_data.navigation.is_none());
    let Some(Alert::Dictionary(alert)) = push.aps.alert else {
        panic!("expected a push alert");
    };
    assert_eq!(
        alert.title.as_deref(),
        Some("New Teammate joined Engineering")
    );
    assert_eq!(
        alert.body.as_deref(),
        Some("Joined automatically by email domain")
    );

    let unnamed_agent = TeamMemberJoinedMetadata {
        member_name: None,
        join_method: TeamMemberJoinMethod::TeamAgent,
        ..metadata
    };
    assert_eq!(
        unnamed_agent.format_title(None).unwrap(),
        "A team agent joined Engineering"
    );
}

fn account_manager_notice(
    stage: AccountManagerNoticeStage,
    manager_name: Option<&str>,
) -> AccountManagerNoticeMetadata {
    AccountManagerNoticeMetadata {
        grant_id: Uuid::nil(),
        stage,
        manager_name: manager_name.map(str::to_owned),
        settings_url: Some("https://app.example/app/settings/account-managers".to_owned()),
    }
}

#[test]
fn account_manager_notices_round_trip_and_old_rows_without_optional_fields_read() {
    let notice = account_manager_notice(AccountManagerNoticeStage::FirstUsed, Some("Helper"));
    let event: NotifEvent = serde_json::from_value(
        serde_json::to_value(NotifEvent::AccountManagerNotice(notice.clone())).unwrap(),
    )
    .unwrap();
    let NotifEvent::AccountManagerNotice(read) = event else {
        panic!("expected an account manager notice, got {event:?}");
    };
    assert_eq!(read, notice);

    let event: NotifEvent = serde_json::from_value(serde_json::json!({
        "tag": "account_manager_notice",
        "content": {
            "grantId": "00000000-0000-0000-0000-000000000000",
            "stage": "claimed",
        },
    }))
    .unwrap();
    let NotifEvent::AccountManagerNotice(read) = event else {
        panic!("expected an account manager notice, got {event:?}");
    };
    assert_eq!(read.stage, AccountManagerNoticeStage::Claimed);
    assert_eq!(read.manager_name, None);
}

#[test]
fn account_manager_notice_titles_name_the_agent_and_the_stage() {
    let title = |stage, name| {
        account_manager_notice(stage, name)
            .format_title(None)
            .unwrap()
    };
    assert_eq!(
        title(AccountManagerNoticeStage::Approved, Some("Helper")),
        "Helper was approved to manage your account"
    );
    assert_eq!(
        title(AccountManagerNoticeStage::Claimed, Some("Helper")),
        "Helper now has access to your account"
    );
    assert_eq!(
        title(AccountManagerNoticeStage::FirstUsed, Some("  ")),
        "An agent started acting on your account"
    );
}

#[test]
fn account_manager_notice_emails_escape_the_name_and_link_to_settings() {
    use notification_core::models::NotificationExtEmail;

    let email = account_manager_notice(
        AccountManagerNoticeStage::Claimed,
        Some("<b>Helper</b>\nBot"),
    )
    .format_email();

    assert!(!email.subject.contains('\n'));
    assert!(email.body.contains("&lt;b&gt;Helper&lt;/b&gt;"));
    assert!(!email.body.contains("<b>Helper"));
    assert!(
        email
            .body
            .contains(r#"href="https://app.example/app/settings/account-managers""#)
    );
    assert!(email.text.unwrap().contains("revoke"));
}

#[test]
fn each_grant_stage_has_its_own_email_rate_limit_bucket() {
    use notification_core::models::NotificationExtEmail;

    let key = |stage, name| {
        serde_json::to_value(account_manager_notice(stage, name).rate_limit_key()).unwrap()
    };
    assert_ne!(
        key(AccountManagerNoticeStage::Approved, None),
        key(AccountManagerNoticeStage::Claimed, None)
    );
    assert_eq!(
        key(AccountManagerNoticeStage::Approved, None),
        key(AccountManagerNoticeStage::Approved, Some("Other"))
    );
}

#[test]
fn channel_message_with_a_bare_angle_bracket_still_has_a_body() {
    let notification = ChannelMessageSendMetadata {
        message_content: "use <name> here".to_string(),
        ..bot_channel_message_send()
    };

    assert_eq!(notification.format_body(None).unwrap(), "use <name> here");
}

#[test]
fn channel_message_with_a_bare_angle_bracket_keeps_its_mentions() {
    let notification = ChannelMessageSendMetadata {
        message_content: r#"if a < b ask <m-user-mention>{"userId":"macro|someone@example.com","email":"someone@example.com"}</m-user-mention>"#
            .to_string(),
        ..bot_channel_message_send()
    };

    let body = notification.format_body(None).unwrap();
    assert!(body.starts_with("if a < b ask "), "{body}");
    assert!(!body.contains("m-user-mention"), "{body}");
}
