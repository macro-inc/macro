use super::*;
use crate::booking_links::BookingLinks;

#[tokio::test]
async fn a_link_on_another_account_books_there_and_its_bookings_stay_after_a_change() {
    let calendar = Arc::new(Calendar::default());
    let service = TestService::new(Arc::new(Memory::default()), calendar.clone(), Members);
    let mut p = profile(None);
    p.event_types[0].email_link_id = Some(WORK_INBOX);
    let mut p = service.save("admin", None, p).await.unwrap();

    let record = service
        .book(p.id, p.event_types[0].id, request())
        .await
        .unwrap();
    assert_eq!(record.booking.status, BookingStatus::Confirmed);
    assert_eq!(
        record.calendar_id,
        Some(pinned_calendar("admin", Some(WORK_INBOX)))
    );
    assert_eq!(
        calendar.busy_inboxes.lock().unwrap().as_slice(),
        [Some(WORK_INBOX)],
        "availability requires the chosen account to take the booking"
    );

    // Moving the link to another account leaves its existing bookings where
    // they were made.
    p.event_types[0].email_link_id = Some(SIDE_INBOX);
    service.save("admin", None, p).await.unwrap();
    let date = record.booking.starts_at.date_naive();
    let slots = service
        .replacement_slots(record.booking.id, record.token, date, None)
        .await
        .unwrap();
    assert_eq!(
        calendar.busy_inboxes.lock().unwrap().last(),
        Some(&Some(WORK_INBOX))
    );
    let moved = service
        .reschedule(record.booking.id, record.token, slots[1].starts_at, None)
        .await
        .unwrap();
    assert_eq!(moved.calendar_id, record.calendar_id);
    assert_eq!(moved.event.email_link_id, Some(WORK_INBOX));
}

#[tokio::test]
async fn only_personal_links_choose_an_account() {
    let service = TestService::new(
        Arc::new(Memory::default()),
        Arc::new(Calendar::default()),
        Members,
    );
    let team = Some(Uuid::new_v4());
    let mut team_profile = profile(team);
    team_profile.event_types[0].email_link_id = Some(WORK_INBOX);
    assert!(matches!(
        service.save("admin", team, team_profile).await,
        Err(Error::InvalidSetting(SettingsRule::TeamAccount))
    ));

    let personal = service.list_links("admin", None, None).await.unwrap();
    assert_eq!(personal.accounts.len(), 2);
    assert_eq!(personal.accounts[0].email_link_id, WORK_INBOX);
    assert!(
        service
            .list_links("admin", team, None)
            .await
            .unwrap()
            .accounts
            .is_empty()
    );
}

#[tokio::test]
async fn a_link_books_only_on_an_account_that_can_take_its_bookings() {
    let memory = Arc::new(Memory::default());
    let service = TestService::new(memory.clone(), Arc::new(Calendar::default()), Members);
    let removed = Uuid::from_u128(0x9);
    let mut p = profile(None);
    p.event_types[0].email_link_id = Some(removed);
    assert!(matches!(
        service.save("admin", None, p.clone()).await,
        Err(Error::InvalidSetting(SettingsRule::EmailLinkId))
    ));

    p.event_types[0].email_link_id = Some(SIDE_INBOX);
    p.event_types[0].google_meet = true;
    assert!(
        matches!(
            service.save("admin", None, p.clone()).await,
            Err(Error::InvalidSetting(SettingsRule::VideoMeetings))
        ),
        "a video meeting needs an account that can add one"
    );
    p.event_types[0].google_meet = false;
    service.save("admin", None, p).await.unwrap();

    // An account removed after it was chosen does not block saving the
    // profile's other changes, or turning its video meeting off; the link
    // just takes no bookings.
    for owned in memory.profiles.lock().unwrap().values_mut() {
        owned.profile.event_types[0].email_link_id = Some(removed);
        owned.profile.event_types[0].google_meet = true;
    }
    let mut renamed = service.settings("admin", None).await.unwrap();
    renamed.name = "Renamed".into();
    let renamed = service.save("admin", None, renamed).await.unwrap();
    let mut video_off = renamed;
    video_off.event_types[0].google_meet = false;
    let video_off = service.save("admin", None, video_off).await.unwrap();
    let mut video_on = video_off;
    video_on.event_types[0].google_meet = true;
    assert!(
        matches!(
            service.save("admin", None, video_on).await,
            Err(Error::InvalidSetting(SettingsRule::EmailLinkId))
        ),
        "asking a removed account for a video meeting is a new choice"
    );
}

#[tokio::test]
async fn a_personal_booking_page_waits_for_a_calendar_that_can_take_bookings() {
    let calendar = Arc::new(Calendar::default());
    calendar.no_accounts.store(true, Ordering::SeqCst);
    let memory = Arc::new(Memory::default());
    let service = TestService::new(memory.clone(), calendar.clone(), Members);

    // Older bundles sent this default link immediately after reading an empty page.
    let mut initial = profile(None);
    initial.name = "My calendar".into();
    initial.schedules[0].name = "Working hours".into();
    initial.schedules[0].weekly[0].windows.clear();
    initial.schedules[0].weekly[6].windows.clear();
    let link = &mut initial.event_types[0];
    link.title = "My's Booking Link".into();
    link.slug = "my-s-booking-link".into();
    link.description = "Book a meeting with My".into();
    link.macro_call = true;
    link.notice_minutes = 120;
    link.horizon_days = 60;
    let refusal = service
        .save("admin", None, initial.clone())
        .await
        .unwrap_err();
    assert!(matches!(
        refusal,
        Error::InvalidSetting(SettingsRule::BookingCalendar)
    ));
    assert_eq!(
        refusal.to_string(),
        "Connect a calendar to create a booking link"
    );
    assert_eq!(service.settings("admin", None).await.unwrap().revision, 0);

    // A team page needs no personal calendar of its creator's.
    let team = Some(Uuid::new_v4());
    service.save("admin", team, profile(team)).await.unwrap();

    // The first calendar lets the page start; a page already saved keeps
    // saving after its calendars are gone.
    calendar.no_accounts.store(false, Ordering::SeqCst);
    let saved = service.save("admin", None, initial).await.unwrap();
    calendar.no_accounts.store(true, Ordering::SeqCst);
    service.save("admin", None, saved).await.unwrap();
}
