use models_permissions::share_permission::access_level::AccessLevel;

use super::*;

fn share(
    link_share: Option<Option<LinkShare>>,
    level: Option<Option<AccessLevel>>,
) -> UpdateSharePermissionRequestV2 {
    UpdateSharePermissionRequestV2 {
        link_share,
        link_share_access_level: level,
        team_share_access_level: None,
        channel_share_permissions: None,
    }
}

#[test]
fn an_artifact_link_grants_view_at_most() {
    for public_links in [ArtifactPublicLinks::Allowed, ArtifactPublicLinks::Refused] {
        for refused in [
            share(
                Some(Some(LinkShare::Team)),
                Some(Some(AccessLevel::Comment)),
            ),
            share(Some(Some(LinkShare::Team)), Some(Some(AccessLevel::Edit))),
            share(None, Some(Some(AccessLevel::Edit))),
            share(
                Some(Some(LinkShare::Public)),
                Some(Some(AccessLevel::Comment)),
            ),
        ] {
            assert!(
                validate_artifact_link_share(Some("artifact"), Some(&refused), public_links)
                    .is_err(),
                "{refused:?}"
            );
        }

        for allowed in [
            share(Some(Some(LinkShare::Team)), Some(Some(AccessLevel::View))),
            share(Some(Some(LinkShare::Team)), None),
            share(Some(None), None),
            share(None, None),
        ] {
            validate_artifact_link_share(Some("artifact"), Some(&allowed), public_links).unwrap();
        }
    }
}

#[test]
fn an_artifact_is_public_only_while_its_owners_team_allows_it() {
    for public in [
        share(Some(Some(LinkShare::Public)), Some(Some(AccessLevel::View))),
        share(Some(Some(LinkShare::Public)), None),
    ] {
        assert!(
            validate_artifact_link_share(
                Some("artifact"),
                Some(&public),
                ArtifactPublicLinks::Refused
            )
            .is_err(),
            "{public:?}"
        );
        validate_artifact_link_share(
            Some("artifact"),
            Some(&public),
            ArtifactPublicLinks::Allowed,
        )
        .unwrap();
    }
}

#[test]
fn other_documents_keep_their_link_levels() {
    let edit_link = share(Some(Some(LinkShare::Public)), Some(Some(AccessLevel::Edit)));
    validate_artifact_link_share(Some("md"), Some(&edit_link), ArtifactPublicLinks::Refused)
        .unwrap();
    validate_artifact_link_share(None, Some(&edit_link), ArtifactPublicLinks::Refused).unwrap();
}

#[tokio::test]
async fn an_artifact_is_created_only_with_link_sharing_exactly_off() {
    let mut repo = make_mock_repo();
    repo.expect_create_document().times(0);
    let (service, _broker) = make_test_service_with_event_broker(repo);

    for initial_link_share in [
        InitialLinkShare::EntityDefault,
        InitialLinkShare::Exact(LinkShareState::On {
            scope: LinkShare::Team,
            level: AccessLevel::View,
        }),
    ] {
        let mut document = new_document(FileType::Artifact);
        document.sha = crate::domain::models::EMPTY_SHA256.to_string();
        document.initial_link_share = initial_link_share;
        let error = crate::domain::ports::DocumentService::create_document(
            &service,
            &CreationPrincipal::User(test_user()),
            document,
            None,
        )
        .await
        .unwrap_err();
        assert!(matches!(error, DocumentError::BadRequest(_)), "{error:?}");
    }

    // An upload carries bytes, so it is never an artifact's creation.
    let mut upload = new_document(FileType::Artifact);
    upload.initial_link_share = InitialLinkShare::Exact(LinkShareState::Off);
    let error = crate::domain::ports::DocumentService::create_document(
        &service,
        &CreationPrincipal::User(test_user()),
        upload,
        None,
    )
    .await
    .unwrap_err();
    assert!(matches!(error, DocumentError::BadRequest(_)), "{error:?}");
}
