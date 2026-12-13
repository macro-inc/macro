use super::*;
use crate::booking_links::{BookingLinkDraft, BookingLinks};

fn service(memory: Arc<Memory>) -> TestService {
    TestService::new(memory, Arc::new(Calendar::default()), Members)
}

/// Store a page as an older version saved it, bypassing the service.
async fn stored(memory: &Arc<Memory>, team: Option<Uuid>, name: &str) -> Uuid {
    let mut page = profile(team);
    page.name = name.into();
    let id = page.id;
    memory
        .save_profile(OwnedProfile {
            user_id: team.is_none().then(|| "admin".into()),
            team_id: team,
            profile: page,
        })
        .await
        .unwrap();
    id
}

#[tokio::test]
async fn a_new_page_starts_with_whose_page_it_is() {
    let service = service(Arc::new(Memory::default()));
    let team = Some(Uuid::new_v4());

    assert_eq!(
        service.settings("admin", None).await.unwrap().name,
        "Ada Lovelace"
    );
    assert_eq!(
        service.settings("member", team).await.unwrap().name,
        "Analytical Engines"
    );
    assert_eq!(
        service.settings("member", None).await.unwrap().name,
        "",
        "a person without a name starts with none"
    );
}

#[tokio::test]
async fn a_page_saved_with_the_old_default_or_no_name_shows_whose_it_is() {
    let memory = Arc::new(Memory::default());
    let service = service(memory.clone());
    let team = Some(Uuid::new_v4());

    for name in [LEGACY_DEFAULT_NAME, "", "  "] {
        let personal = stored(&memory, None, name).await;
        let shared = stored(&memory, team, name).await;
        assert_eq!(
            service.public_profile(personal).await.unwrap().name,
            "Ada Lovelace"
        );
        assert_eq!(
            service.settings("admin", None).await.unwrap().name,
            "Ada Lovelace"
        );
        assert_eq!(
            service.public_profile(shared).await.unwrap().name,
            "Analytical Engines"
        );
        memory.profiles.lock().unwrap().clear();
    }
}

#[tokio::test]
async fn a_name_the_owner_typed_shows_as_typed() {
    let memory = Arc::new(Memory::default());
    let service = service(memory.clone());
    let id = stored(&memory, None, "Mein Kalender").await;

    assert_eq!(
        service.public_profile(id).await.unwrap().name,
        "Mein Kalender"
    );
    assert_eq!(
        service.settings("admin", None).await.unwrap().name,
        "Mein Kalender"
    );
}

#[tokio::test]
async fn clearing_the_name_saves_and_shows_whose_page_it_is_again() {
    let service = service(Arc::new(Memory::default()));
    let mut page = profile(None);
    page.name = String::new();

    let saved = service.save("admin", None, page).await.unwrap();

    assert_eq!(saved.name, "Ada Lovelace");
    assert_eq!(
        service.public_profile(saved.id).await.unwrap().name,
        "Ada Lovelace"
    );
}

fn stored_name(memory: &Memory, id: Uuid) -> String {
    memory.profiles.lock().unwrap()[&id].profile.name.clone()
}

#[tokio::test]
async fn saving_the_name_a_read_filled_in_keeps_the_page_unnamed() {
    let memory = Arc::new(Memory::default());
    let service = service(memory.clone());
    let team = Some(Uuid::new_v4());

    for (user, team, name) in [
        ("admin", None, "Ada Lovelace"),
        ("member", team, "Analytical Engines"),
    ] {
        let mut page = profile(team);
        page.name = service.settings(user, team).await.unwrap().name;

        let saved = service.save(user, team, page).await.unwrap();

        assert_eq!(saved.name, name);
        assert_eq!(stored_name(&memory, saved.id), "", "follows later renames");
    }
}

#[tokio::test]
async fn adding_a_booking_link_keeps_the_page_unnamed() {
    let memory = Arc::new(Memory::default());
    let service = service(memory.clone());
    let base = profile(None);
    let mut draft = BookingLinkDraft::from_parts(&base.event_types[0], &base.schedules[0]);
    draft.event.hosts = vec!["admin".into()];

    let link = service.create_link("admin", None, draft).await.unwrap();

    assert_eq!(stored_name(&memory, link.profile_id), "");
    assert_eq!(
        service.public_profile(link.profile_id).await.unwrap().name,
        "Ada Lovelace"
    );
}

#[tokio::test]
async fn a_typed_name_is_saved_as_typed() {
    let memory = Arc::new(Memory::default());
    let service = service(memory.clone());
    let mut page = profile(None);
    page.name = "Office hours".into();

    let saved = service.save("admin", None, page).await.unwrap();

    assert_eq!(saved.name, "Office hours");
    assert_eq!(stored_name(&memory, saved.id), "Office hours");
}

/// A directory where every person and team goes by one name.
struct Named(String);
impl Directory for Named {
    async fn user_teams(&self, user: &str) -> Result<Vec<Uuid>, Error> {
        Members.user_teams(user).await
    }
    async fn members(&self, team: Uuid) -> Result<Vec<TeamMember>, Error> {
        Members.members(team).await
    }
    async fn user_name(&self, _: &str) -> Result<Option<String>, Error> {
        Ok(Some(self.0.clone()))
    }
    async fn team_name(&self, _: Uuid) -> Result<Option<String>, Error> {
        Ok(Some(self.0.clone()))
    }
}

#[tokio::test]
async fn an_owner_name_over_the_page_name_limit_still_saves() {
    let long = "名".repeat(80);
    let memory = Arc::new(Memory::default());
    let service = Service::new(
        memory.clone(),
        Arc::new(Calendar::default()),
        Named(long.clone()),
    );
    let mut page = profile(None);
    page.name = service.settings("admin", None).await.unwrap().name;

    let saved = service.save("admin", None, page).await.unwrap();

    assert_eq!(saved.name, long);
    assert_eq!(stored_name(&memory, saved.id), "");
}

/// A directory whose name lookups fail, as during a database outage.
struct NamesUnavailable;
impl Directory for NamesUnavailable {
    async fn user_teams(&self, user: &str) -> Result<Vec<Uuid>, Error> {
        Members.user_teams(user).await
    }
    async fn members(&self, team: Uuid) -> Result<Vec<TeamMember>, Error> {
        Members.members(team).await
    }
    async fn user_name(&self, _: &str) -> Result<Option<String>, Error> {
        Err(Error::Unavailable)
    }
    async fn team_name(&self, _: Uuid) -> Result<Option<String>, Error> {
        Err(Error::Unavailable)
    }
}

#[tokio::test]
async fn a_failed_name_lookup_shows_the_page_without_a_name() {
    let memory = Arc::new(Memory::default());
    let id = stored(&memory, None, "").await;
    let service = Service::new(
        memory.clone(),
        Arc::new(Calendar::default()),
        NamesUnavailable,
    );

    let page = service.public_profile(id).await.unwrap();

    assert_eq!(page.name, "");
    assert_eq!(page.event_types.len(), 1);
    assert_eq!(service.settings("admin", None).await.unwrap().name, "");
}

#[tokio::test]
async fn a_failed_name_lookup_fails_the_save_before_anything_is_stored() {
    let memory = Arc::new(Memory::default());
    let service = Service::new(
        memory.clone(),
        Arc::new(Calendar::default()),
        NamesUnavailable,
    );

    assert!(matches!(
        service.save("admin", None, profile(None)).await,
        Err(Error::Unavailable)
    ));
    assert!(memory.profiles.lock().unwrap().is_empty());
}

#[tokio::test]
async fn booking_text_limits_count_characters_and_identify_the_rejected_field() {
    let service = TestService::new(
        Arc::new(Memory::default()),
        Arc::new(Calendar::default()),
        Members,
    );
    let mut page = profile(None);
    page.name = "名".repeat(200);
    page.description = "é".repeat(4000);
    page.schedules[0].name = "名".repeat(100);
    page.event_types[0].title = "é".repeat(200);
    page.event_types[0].description = "名".repeat(4000);
    page.event_types[0].location = "é".repeat(2000);
    let mut saved = service.save("admin", None, page).await.unwrap();
    saved.event_types[0].title.push('a');
    let refusal = service.save("admin", None, saved).await.unwrap_err();
    assert!(matches!(
        refusal,
        Error::InvalidSetting(SettingsRule::Title)
    ));
    assert_eq!(
        refusal.to_string(),
        "Give the booking link a title of at most 200 characters."
    );
}
