use super::*;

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
async fn a_save_is_reported_saved_when_the_name_lookup_fails_after_it() {
    let memory = Arc::new(Memory::default());
    let service = Service::new(
        memory.clone(),
        Arc::new(Calendar::default()),
        NamesUnavailable,
    );
    let mut page = profile(None);
    page.name = String::new();

    let saved = service.save("admin", None, page).await.unwrap();

    assert_eq!(saved.revision, 1);
    assert_eq!(saved.name, "");
    assert!(matches!(
        service.public_profile(saved.id).await,
        Err(Error::Unavailable)
    ));
}
