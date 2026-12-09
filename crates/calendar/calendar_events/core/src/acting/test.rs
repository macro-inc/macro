use super::*;
use crate::models::{AttendeeResponseStatus, CalendarAttendee};

fn attendee(email: &str, is_self: bool) -> CalendarAttendee {
    CalendarAttendee {
        email: email.to_string(),
        display_name: None,
        response_status: AttendeeResponseStatus::NeedsAction,
        is_organizer: false,
        is_optional: false,
        is_self,
        comment: None,
    }
}

fn inbox(link_id: u128, email: &str) -> OwnedInbox {
    OwnedInbox {
        link_id: Uuid::from_u128(link_id),
        email: email.to_string(),
        provider: CalendarProvider::Google,
        writable_calendar_ids: Vec::new(),
        ownership: InboxOwnership::Own,
    }
}

fn linked_inbox(link_id: u128, email: &str) -> OwnedInbox {
    OwnedInbox {
        ownership: InboxOwnership::Linked,
        ..inbox(link_id, email)
    }
}

#[test]
fn from_owned_empty_is_none() {
    assert!(ActorInboxes::from_owned(Vec::new()).is_none());
}

#[test]
fn from_owned_does_not_add_addresses_that_were_not_supplied() {
    let actor = ActorInboxes::from_owned(vec![inbox(1, "jackson@example.com")])
        .expect("owned addresses remain after normalize");
    assert!(actor.matches("jackson@example.com"));
    assert!(!actor.matches("jacob@example.com"));
}

#[test]
fn actor_inboxes_dedupe_and_match_case_insensitively() {
    let actor = ActorInboxes::from_owned(vec![
        inbox(1, "Jackson@example.com"),
        inbox(1, "jackson@example.com"),
        inbox(1, "JACKSON@example.com"),
    ])
    .expect("owned addresses remain after normalize");
    assert!(actor.matches("JACKSON@EXAMPLE.COM"));
    assert_eq!(actor.iter().collect::<Vec<_>>(), ["jackson@example.com"]);
}

#[test]
fn mark_attendees_marks_only_the_copys_inbox() {
    let actor = ActorInboxes::from_owned(vec![
        inbox(1, "jackson@example.com"),
        inbox(2, "jacob@example.com"),
    ])
    .expect("owned addresses remain after normalize");
    let mut attendees = vec![
        attendee("jacob@example.com", true),
        attendee("jackson@example.com", false),
        attendee("olivia@example.com", true),
    ];
    actor.mark_attendees(&mut attendees, Uuid::from_u128(1));
    assert!(
        !attendees[0].is_self,
        "another owned inbox is not this copy's"
    );
    assert!(attendees[1].is_self);
    assert!(!attendees[2].is_self);
}

#[test]
fn a_copy_of_an_inbox_the_actor_does_not_own_marks_nobody() {
    let actor = ActorInboxes::from_owned(vec![inbox(1, "jackson@example.com")])
        .expect("owned addresses remain after normalize");
    let mut attendees = vec![attendee("jackson@example.com", true)];
    actor.mark_attendees(&mut attendees, Uuid::from_u128(9));
    assert!(!attendees[0].is_self);
}

#[test]
fn own_organizers_are_each_address_and_only_the_group_calendars_an_inbox_writes() {
    let team = format!("c_team{GOOGLE_GROUP_CALENDAR_DOMAIN}");
    let shouted = format!("C_SIDE{}", GOOGLE_GROUP_CALENDAR_DOMAIN.to_uppercase());
    let jackson = OwnedInbox {
        writable_calendar_ids: vec![
            "jackson@example.com".to_string(),
            team.clone(),
            "olivia@example.com".to_string(),
            "primary".to_string(),
            "AAMkAGI2TG93AAA=".to_string(),
        ],
        ..inbox(1, "jackson@example.com")
    };
    let jacob = OwnedInbox {
        writable_calendar_ids: vec![shouted.clone(), "ana@example.com".to_string()],
        ..inbox(2, "jacob@example.com")
    };

    let own = OwnOrganizers::of(&[jackson.clone(), jacob]);

    assert_eq!(own.addresses, ["jackson@example.com", "jacob@example.com"]);
    assert_eq!(
        own.group_calendars,
        [team.clone(), shouted],
        "a colleague's primary calendar is writable but its id is their address"
    );
    assert!(
        jackson.organizes("olivia@example.com"),
        "the inbox may still act as the organizer of what it can write"
    );
}

#[test]
fn linked_inboxes_select_and_mark_own_copy_without_entering_own_organizers() {
    let linked = OwnedInbox {
        writable_calendar_ids: vec![format!("c_linked{GOOGLE_GROUP_CALENDAR_DOMAIN}")],
        ..linked_inbox(2, "linked@example.com")
    };
    let own_box = inbox(1, "primary@example.com");
    let own = OwnOrganizers::of(&[own_box.clone(), linked.clone()]);
    assert_eq!(own.addresses, ["primary@example.com"]);
    assert!(own.group_calendars.is_empty());

    let actor = ActorInboxes::from_owned(vec![own_box, linked]).unwrap();
    assert!(actor.select("linked@example.com").is_some());
    assert!(actor.through(Uuid::from_u128(2)).is_some());
    assert!(actor.through_owned(Uuid::from_u128(2)).is_none());
    assert_eq!(
        actor.owned().unwrap().iter().collect::<Vec<_>>(),
        ["primary@example.com"]
    );

    let mut attendees = vec![
        attendee("primary@example.com", true),
        attendee("linked@example.com", false),
    ];
    actor.mark_attendees(&mut attendees, Uuid::from_u128(2));
    assert!(!attendees[0].is_self);
    assert!(attendees[1].is_self);
}
