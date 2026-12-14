use super::*;
use feature_flags_core::fake::FakeFeatureFlags;
use feature_flags_core::{FlagSnapshot, FlagValue};
use properties_types::service::property_option::PropertyOptionValue;

const USER: &str = "macro|person@example.com";

/// Edits only the caller's own catalog; every write succeeds.
#[derive(Default)]
struct Repo {
    /// The catalog `catalog_of` reports for any option.
    option_catalog: Option<StatusCatalog>,
    /// Whether every option is a built-in.
    built_in: bool,
    /// The catalog the last update or archive wrote.
    written: std::sync::Mutex<Option<StatusCatalog>>,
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
    async fn is_built_in(&self, _option_id: Uuid) -> anyhow::Result<bool> {
        Ok(self.built_in)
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
        catalog: StatusCatalog,
        _option_id: Uuid,
        _name: Option<&str>,
        _color: Option<&str>,
    ) -> anyhow::Result<StatusWriteOutcome> {
        *self.written.lock().unwrap() = Some(catalog);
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
        catalog: StatusCatalog,
        _option_id: Uuid,
    ) -> anyhow::Result<StatusWriteOutcome> {
        *self.written.lock().unwrap() = Some(catalog);
        Ok(StatusWriteOutcome::Done(option()))
    }
}

fn service(
    enabled: bool,
    option_catalog: Option<StatusCatalog>,
) -> StatusOptionsService<Repo, FakeFeatureFlags> {
    service_with(
        enabled,
        Repo {
            option_catalog,
            ..Repo::default()
        },
    )
}

fn service_with(enabled: bool, repo: Repo) -> StatusOptionsService<Repo, FakeFeatureFlags> {
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        MacroUserIdStr::parse_from_str(USER).unwrap(),
        Ok(FlagSnapshot::new([(
            CUSTOM_TASK_STATUSES_FLAG.key().into(),
            FlagValue::Boolean(enabled),
        )])),
    );
    StatusOptionsService::new(repo, flags)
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
async fn every_edit_says_custom_statuses_are_off_without_the_flag() {
    let user = MacroUserIdStr::parse_from_str(USER).unwrap();
    let rename = || UpdateStatusOptionRequest {
        team_id: None,
        name: Some("Shipped".into()),
        color: None,
    };
    // An existing status, a built-in one, and one that doesn't exist.
    for repo in [
        Repo {
            option_catalog: Some(StatusCatalog::Personal),
            ..Repo::default()
        },
        Repo {
            built_in: true,
            ..Repo::default()
        },
        Repo::default(),
    ] {
        let service = service_with(false, repo);
        let errors = [
            service
                .create(&user, &create(None, "Queued", "unstarted", None))
                .await
                .unwrap_err(),
            service
                .update(&user, Uuid::now_v7(), &rename())
                .await
                .unwrap_err(),
            service
                .reorder(
                    &user,
                    &ReorderStatusOptionsRequest {
                        team_id: None,
                        option_ids: vec![Uuid::now_v7()],
                    },
                )
                .await
                .unwrap_err(),
            service
                .archive(&user, Uuid::now_v7(), None)
                .await
                .unwrap_err(),
        ];
        for error in errors {
            assert!(
                matches!(error, StatusOptionsError::FeatureDisabled),
                "{error:?}"
            );
            assert_eq!(
                error.to_string(),
                "custom task statuses are not enabled for this team"
            );
        }
        assert!(service.repository.written.lock().unwrap().is_none());
    }
}

#[tokio::test]
async fn a_missing_status_is_not_found_with_the_flag() {
    let user = MacroUserIdStr::parse_from_str(USER).unwrap();
    let service = service(true, None);
    let error = service
        .update(
            &user,
            Uuid::now_v7(),
            &UpdateStatusOptionRequest {
                team_id: None,
                name: Some("Shipped".into()),
                color: None,
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(error, StatusOptionsError::NotFound), "{error:?}");
    let error = service
        .archive(&user, Uuid::now_v7(), None)
        .await
        .unwrap_err();
    assert!(matches!(error, StatusOptionsError::NotFound), "{error:?}");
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
        .archive(&user, Uuid::now_v7(), None)
        .await
        .unwrap_err();
    assert!(matches!(error, StatusOptionsError::Forbidden));

    let error = service(true, None)
        .update(
            &user,
            Uuid::now_v7(),
            &UpdateStatusOptionRequest {
                team_id: None,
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

#[tokio::test]
async fn a_built_in_edit_changes_the_named_catalog() {
    let user = MacroUserIdStr::parse_from_str(USER).unwrap();
    let built_in = || Repo {
        built_in: true,
        ..Repo::default()
    };

    // Without a team, the caller's own catalog.
    let service = service_with(true, built_in());
    let rename = UpdateStatusOptionRequest {
        team_id: None,
        name: Some("Shipped".into()),
        color: None,
    };
    service
        .update(&user, Uuid::now_v7(), &rename)
        .await
        .unwrap();
    assert_eq!(
        *service.repository.written.lock().unwrap(),
        Some(StatusCatalog::Personal)
    );
    service.archive(&user, Uuid::now_v7(), None).await.unwrap();
    assert_eq!(
        *service.repository.written.lock().unwrap(),
        Some(StatusCatalog::Personal)
    );

    // A team's needs its owner or an admin.
    let service = service_with(true, built_in());
    let team = Some(Uuid::now_v7());
    let error = service
        .update(
            &user,
            Uuid::now_v7(),
            &UpdateStatusOptionRequest {
                team_id: team,
                ..rename
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(error, StatusOptionsError::Forbidden));
    let error = service
        .archive(&user, Uuid::now_v7(), team)
        .await
        .unwrap_err();
    assert!(matches!(error, StatusOptionsError::Forbidden));
    assert!(service.repository.written.lock().unwrap().is_none());
}
