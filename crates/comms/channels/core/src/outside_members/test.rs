use std::collections::HashSet;

use chrono::{TimeZone, Utc};
use uuid::Uuid;

use macro_user_id::cowlike::CowLike;

use super::*;
use crate::models::{ChannelListItem, ChannelParticipant, ParticipantRole};

/// A consumer mail provider, kept apart from the address so it reads as a
/// domain rather than a person.
const CONSUMER_DOMAIN: &str = "gmail.com";
const VIEWER: &str = "macro|viewer@company.example";
const TEAMMATE: &str = "macro|teammate@company.example";
const COLLEAGUE: &str = "macro|colleague@company.example";
const CUSTOMER: &str = "macro|buyer@customer.example";
const AGENT: &str = "macro|helper@agents.invalid";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id)
        .expect("valid test user id")
        .into_owned()
}

fn member(user_id: &str) -> ChannelParticipant {
    ChannelParticipant {
        channel_id: Uuid::nil(),
        user_id: user_id.to_string(),
        role: ParticipantRole::Member,
        joined_at: Utc.timestamp_opt(0, 0).unwrap(),
        left_at: None,
    }
}

fn channel(
    name: Option<&str>,
    channel_type: ChannelType,
    members: Vec<ChannelParticipant>,
) -> ChannelWithParticipants {
    ChannelWithParticipants {
        channel: ChannelListItem {
            id: Uuid::nil(),
            name: name.map(str::to_string),
            channel_type,
            org_id: None,
            team_id: None,
            auto_join_team: false,
            created_at: Utc.timestamp_opt(0, 0).unwrap(),
            updated_at: Utc.timestamp_opt(0, 0).unwrap(),
            owner_id: user(VIEWER),
        },
        participants: members,
        is_participant: true,
    }
}

fn roster() -> HashSet<MacroUserIdStr<'static>> {
    [user(VIEWER), user(TEAMMATE)].into_iter().collect()
}

fn emails(members: &[OutsideMember]) -> Vec<&str> {
    members.iter().map(|member| member.email.as_str()).collect()
}

#[test]
fn a_named_channel_lists_only_the_people_outside_the_viewers_team_and_domain() {
    let consumer = format!("macro|someone@{CONSUMER_DOMAIN}");
    let mut left = member("macro|former@customer.example");
    left.left_at = Some(Utc.timestamp_opt(1, 0).unwrap());
    let support = channel(
        Some("support team"),
        ChannelType::Private,
        vec![
            member(VIEWER),
            member(TEAMMATE),
            member(COLLEAGUE),
            member(AGENT),
            member(CUSTOMER),
            member(&consumer),
            left,
        ],
    );
    let names: NameLookup = [(user(CUSTOMER), "Customer Contact".to_string())]
        .into_iter()
        .collect();

    let outside = outside_members(&support, &user(VIEWER), &roster(), &names);

    assert_eq!(
        outside,
        vec![
            OutsideMember {
                name: Some("Customer Contact".to_string()),
                email: "buyer@customer.example".to_string(),
                work_domain: Some("customer.example".to_string()),
            },
            OutsideMember {
                name: None,
                email: format!("someone@{CONSUMER_DOMAIN}"),
                work_domain: None,
            },
        ]
    );
}

#[test]
fn unnamed_channels_direct_messages_and_channels_the_viewer_is_not_in_list_nobody() {
    let members = vec![member(VIEWER), member(CUSTOMER)];
    let mut not_joined = channel(Some("open room"), ChannelType::Public, members.clone());
    not_joined.is_participant = false;
    let cases = [
        channel(None, ChannelType::Private, members.clone()),
        channel(Some("  "), ChannelType::Private, members.clone()),
        channel(Some("buyer"), ChannelType::DirectMessage, members),
        not_joined,
    ];

    for case in cases {
        assert!(
            outside_members(&case, &user(VIEWER), &roster(), &NameLookup::new()).is_empty(),
            "{:?} lists outside members",
            case.channel.name
        );
    }
}

#[test]
fn a_viewer_on_a_free_mail_domain_still_sees_others_on_that_domain() {
    let viewer = user(&format!("macro|viewer@{CONSUMER_DOMAIN}"));
    let neighbour = format!("macro|neighbour@{CONSUMER_DOMAIN}");
    let room = channel(
        Some("book club"),
        ChannelType::Private,
        vec![member(viewer.as_ref()), member(&neighbour)],
    );

    let outside = outside_members(&room, &viewer, &HashSet::new(), &NameLookup::new());

    let expected = format!("neighbour@{CONSUMER_DOMAIN}");
    assert_eq!(emails(&outside), vec![expected.as_str()]);
}

#[test]
fn a_channel_lists_at_most_the_member_limit() {
    let mut members = vec![member(VIEWER)];
    members.extend(
        (0..OUTSIDE_MEMBER_LIMIT + 5)
            .map(|index| member(&format!("macro|guest{index}@customer.example"))),
    );
    let crowded = channel(Some("all hands"), ChannelType::Public, members);

    let outside = outside_members(&crowded, &user(VIEWER), &roster(), &NameLookup::new());

    assert_eq!(outside.len(), OUTSIDE_MEMBER_LIMIT);
    assert_eq!(outside[0].email, "guest0@customer.example");
}
