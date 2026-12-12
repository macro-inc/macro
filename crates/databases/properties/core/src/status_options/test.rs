use super::*;
use feature_flags_core::fake::FakeFeatureFlags;
use feature_flags_core::{FlagSnapshot, FlagValue};
use properties_types::service::property_option::PropertyOptionValue;

const USER: &str = "macro|person@example.com";

/// Edits only the caller's own catalog; every write succeeds.
struct Repo {
    /// The catalog `catalog_of` reports for any option.
    option_catalog: Option<StatusCatalog>,
}

fn option() -> PropertyOption {
    PropertyOption {
        id: Uuid::nil(),
        property_definition_id: Uuid::nil(),
        display_order: 0,
        value: PropertyOptionValue::String("Queued".into()),
        color: None,
        group: Some("unstarted".into()),
        owner: None,
        source_option_id: None,
        archived: false,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    }
}

impl StatusOptionsRepository for Repo {
    async fn can_edit(&self, _user: &str, catalog: StatusCatalog) -> anyhow::Result<bool> {
        Ok(catalog == StatusCatalog::Personal)
    }
    async fn catalog_of(
        &self,
        _user: &str,
        _option_id: Uuid,
    ) -> anyhow::Result<Option<StatusCatalog>> {
        Ok(self.option_catalog)
    }
    async fn create(
        &self,
        _user: &str,
        _catalog: StatusCatalog,
        _id: Uuid,
        _name: &str,
        _group: StatusCategory,
        _color: Option<&str>,
    ) -> anyhow::Result<StatusWriteOutcome> {
        Ok(StatusWriteOutcome::Done(option()))
    }
    async fn update(
        &self,
        _user: &str,
        _catalog: StatusCatalog,
        _option_id: Uuid,
        _name: Option<&str>,
        _color: Option<&str>,
    ) -> anyhow::Result<StatusWriteOutcome> {
        Ok(StatusWriteOutcome::Done(option()))
    }
    async fn reorder(
        &self,
        _user: &str,
        _catalog: StatusCatalog,
        _ids: &[Uuid],
    ) -> anyhow::Result<bool> {
        Ok(true)
    }
    async fn archive(
        &self,
        _user: &str,
        _catalog: StatusCatalog,
        _option_id: Uuid,
    ) -> anyhow::Result<StatusWriteOutcome> {
        Ok(StatusWriteOutcome::Done(option()))
    }
}

fn service(
    enabled: bool,
    option_catalog: Option<StatusCatalog>,
) -> StatusOptionsService<Repo, FakeFeatureFlags> {
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        MacroUserIdStr::parse_from_str(USER).unwrap(),
        Ok(FlagSnapshot::new([(
            CUSTOM_TASK_STATUSES_FLAG.key().into(),
            FlagValue::Boolean(enabled),
        )])),
    );
    StatusOptionsService::new(Repo { option_catalog }, flags)
}

fn create(
    team_id: Option<Uuid>,
    name: &str,
    group: &str,
    color: Option<&str>,
) -> CreateStatusOptionRequest {
    CreateStatusOptionRequest {
        id: Uuid::now_v7(),
        team_id,
        name: name.into(),
        group: group.into(),
        color: color.map(Into::into),
    }
}

#[tokio::test]
async fn statuses_are_hidden_without_the_flag() {
    let user = MacroUserIdStr::parse_from_str(USER).unwrap();
    let error = service(false, Some(StatusCatalog::Personal))
        .create(&user, &create(None, "Queued", "unstarted", None))
        .await
        .unwrap_err();
    assert!(matches!(error, StatusOptionsError::NotFound));
}

#[tokio::test]
async fn only_editors_change_a_catalog() {
    let user = MacroUserIdStr::parse_from_str(USER).unwrap();
    let team = Uuid::now_v7();

    let error = service(true, None)
        .create(&user, &create(Some(team), "Queued", "unstarted", None))
        .await
        .unwrap_err();
    assert!(matches!(error, StatusOptionsError::Forbidden));

    let error = service(true, Some(StatusCatalog::Team(team)))
        .archive(&user, Uuid::now_v7())
        .await
        .unwrap_err();
    assert!(matches!(error, StatusOptionsError::Forbidden));

    let error = service(true, None)
        .update(
            &user,
            Uuid::now_v7(),
            &UpdateStatusOptionRequest {
                name: None,
                color: None,
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(error, StatusOptionsError::NotFound));
}

#[tokio::test]
async fn a_status_needs_a_name_a_status_group_and_a_hex_color() {
    let user = MacroUserIdStr::parse_from_str(USER).unwrap();
    let service = service(true, Some(StatusCatalog::Personal));
    for request in [
        create(None, "  ", "unstarted", None),
        create(None, "Queued", "in_review", None),
        create(None, "Queued", "unstarted", Some("red")),
    ] {
        let error = service.create(&user, &request).await.unwrap_err();
        assert!(
            matches!(error, StatusOptionsError::Invalid(_)),
            "{request:?}"
        );
    }
    assert!(
        service
            .create(
                &user,
                &create(None, " Queued ", "unstarted", Some("#AABBCC"))
            )
            .await
            .is_ok()
    );
}
