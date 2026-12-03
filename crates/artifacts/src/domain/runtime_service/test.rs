use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;

use chrono::{DateTime, TimeZone, Utc};
use entity_access::domain::models::{
    AccessLevel, Entity, EntityAccessAuth, EntityAccessReceipt, EntityPermission, EntityType,
};
use macro_user_id::user_id::MacroUserIdStr;
use models_permissions::share_permission::access_level::ViewAccessLevel;

use super::ArtifactRuntimeService;
use crate::domain::error::ArtifactError;
use crate::domain::runtime_api::ArtifactRuntimeApi;
use crate::domain::runtime_models::{
    Admission, CREDENTIAL_LIFETIME, CredentialScope, IssuedCredential, MAX_RAIL_PINS, RailPin,
    ViewerConsent, ViewerLevel,
};
use crate::domain::runtime_ports::{
    ArtifactAccess, CredentialIssuer, CredentialLimiter, RailPins, ViewerConsents,
};

const ARTIFACT: &str = "5b2c8f4e-1f3a-4d6b-9a0e-7c1d2e3f4a5b";

fn ava() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|ava@example.com".to_owned()).unwrap()
}

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, 12, 0, 0).unwrap()
}

fn receipt_with(
    auth: EntityAccessAuth,
    level: AccessLevel,
) -> EntityAccessReceipt<ViewAccessLevel> {
    EntityAccessReceipt::try_new(
        auth,
        Entity {
            entity_id: ARTIFACT.to_owned(),
            entity_type: EntityType::Document,
        },
        EntityPermission::AccessLevel {
            access_level: level,
        },
    )
    .unwrap()
}

fn receipt(level: AccessLevel) -> EntityAccessReceipt<ViewAccessLevel> {
    receipt_with(EntityAccessAuth::Authenticated(ava()), level)
}

#[derive(Default)]
struct Issuer {
    issued: Mutex<Vec<(uuid::Uuid, CredentialScope, Duration)>>,
}

impl CredentialIssuer for Issuer {
    async fn issue(
        &self,
        _user: &MacroUserIdStr<'static>,
        artifact_id: uuid::Uuid,
        scope: CredentialScope,
        lifetime: Duration,
    ) -> Result<IssuedCredential, ArtifactError> {
        self.issued
            .lock()
            .unwrap()
            .push((artifact_id, scope, lifetime));
        Ok(IssuedCredential {
            token: "signed".to_owned(),
            expires_at: now(),
        })
    }
}

struct Limiter(Admission);

impl CredentialLimiter for Limiter {
    async fn admit(
        &self,
        _document_id: &str,
        _user: &MacroUserIdStr<'static>,
    ) -> Result<Admission, ArtifactError> {
        Ok(self.0)
    }
}

#[derive(Default)]
struct Consents(Mutex<HashMap<String, ViewerConsent>>);

impl ViewerConsents for Consents {
    async fn live(
        &self,
        document_id: &str,
        _user: &MacroUserIdStr<'static>,
    ) -> Result<Option<ViewerConsent>, ArtifactError> {
        Ok(self.0.lock().unwrap().get(document_id).cloned())
    }

    async fn grant(
        &self,
        document_id: &str,
        _user: &MacroUserIdStr<'static>,
        apps: &BTreeSet<String>,
        now: DateTime<Utc>,
    ) -> Result<ViewerConsent, ArtifactError> {
        let mut consents = self.0.lock().unwrap();
        let consent = consents
            .entry(document_id.to_owned())
            .or_insert(ViewerConsent {
                granted_at: now,
                apps: BTreeSet::new(),
            });
        consent.apps.extend(apps.iter().cloned());
        Ok(consent.clone())
    }

    async fn revoke(
        &self,
        document_id: &str,
        _user: &MacroUserIdStr<'static>,
        _now: DateTime<Utc>,
    ) -> Result<(), ArtifactError> {
        self.0.lock().unwrap().remove(document_id);
        Ok(())
    }
}

#[derive(Default)]
struct Pins(Mutex<Vec<RailPin>>);

impl RailPins for Pins {
    async fn list(&self, _user: &MacroUserIdStr<'static>) -> Result<Vec<RailPin>, ArtifactError> {
        Ok(self.0.lock().unwrap().clone())
    }

    async fn pin(
        &self,
        _user: &MacroUserIdStr<'static>,
        document_id: &str,
        now: DateTime<Utc>,
    ) -> Result<(), ArtifactError> {
        let mut pins = self.0.lock().unwrap();
        if !pins.iter().any(|pin| pin.document_id == document_id) {
            pins.push(RailPin {
                document_id: document_id.to_owned(),
                name: document_id.to_owned(),
                pinned_at: now,
            });
        }
        Ok(())
    }

    async fn unpin(
        &self,
        _user: &MacroUserIdStr<'static>,
        document_id: &str,
    ) -> Result<(), ArtifactError> {
        self.0
            .lock()
            .unwrap()
            .retain(|pin| pin.document_id != document_id);
        Ok(())
    }
}

/// Opens everything but the ids it names, grants its level on every
/// document (`None`: only a link opens it), and says whether the viewer is in
/// the owner's organization.
struct Access(HashSet<String>, Option<AccessLevel>, bool);

impl Default for Access {
    fn default() -> Self {
        Self(HashSet::new(), Some(AccessLevel::Owner), true)
    }
}

impl ArtifactAccess for Access {
    async fn openable(
        &self,
        _user: &MacroUserIdStr<'static>,
        document_ids: &[String],
    ) -> Result<HashSet<String>, ArtifactError> {
        Ok(document_ids
            .iter()
            .filter(|id| !self.0.contains(*id))
            .cloned()
            .collect())
    }

    async fn granted_level(
        &self,
        _user: &MacroUserIdStr<'static>,
        _document_id: &str,
    ) -> Result<Option<AccessLevel>, ArtifactError> {
        Ok(self.1)
    }

    async fn in_owner_organization(
        &self,
        _user: &MacroUserIdStr<'static>,
        _document_id: &str,
    ) -> Result<bool, ArtifactError> {
        Ok(self.2)
    }
}

type Service = ArtifactRuntimeService<Issuer, Limiter, Consents, Pins, Access>;

fn service() -> Service {
    service_with(Limiter(Admission::Admitted), Access::default())
}

fn service_with(limiter: Limiter, access: Access) -> Service {
    ArtifactRuntimeService::new(
        Issuer::default(),
        limiter,
        Consents::default(),
        Pins::default(),
        access,
    )
}

#[tokio::test]
async fn can_view_gets_a_view_credential_and_can_use_up_a_use_credential() {
    for (stored, level, scope) in [
        (AccessLevel::View, ViewerLevel::View, CredentialScope::View),
        (AccessLevel::Comment, ViewerLevel::Use, CredentialScope::Use),
        (AccessLevel::Edit, ViewerLevel::Edit, CredentialScope::Use),
        (AccessLevel::Owner, ViewerLevel::Owner, CredentialScope::Use),
    ] {
        let service = service();
        let credential = service.credential(&receipt(stored)).await.unwrap();
        assert_eq!(credential.level, level);
        assert_eq!(credential.scope, scope);
        let issued = service.issuer.issued.lock().unwrap().clone();
        assert_eq!(
            issued,
            vec![(
                uuid::Uuid::parse_str(ARTIFACT).unwrap(),
                scope,
                CREDENTIAL_LIFETIME
            )]
        );
    }
}

#[tokio::test]
async fn only_a_signed_in_person_gets_a_credential() {
    let service = service();
    for auth in [
        EntityAccessAuth::Unauthenticated,
        EntityAccessAuth::Internal,
    ] {
        let refused = service
            .credential(&receipt_with(auth, AccessLevel::Owner))
            .await;
        assert!(matches!(refused, Err(ArtifactError::NoActingUser)));
    }
    assert!(service.issuer.issued.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_limited_viewer_is_refused_before_anything_is_signed() {
    let service = service_with(
        Limiter(Admission::Limited {
            retry_after: Duration::from_millis(200),
        }),
        Access::default(),
    );
    let refused = service.credential(&receipt(AccessLevel::View)).await;
    assert!(matches!(
        refused,
        Err(ArtifactError::RateLimited {
            retry_after_seconds: 1
        })
    ));
    assert!(service.issuer.issued.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_credential_carries_the_viewers_consent_until_it_is_withdrawn() {
    let service = service();
    let viewer = receipt(AccessLevel::View);
    assert_eq!(service.credential(&viewer).await.unwrap().consent, None);

    let granted = service
        .grant_consent(&viewer, BTreeSet::new(), now())
        .await
        .unwrap();
    let again = service
        .grant_consent(&viewer, BTreeSet::new(), now() + chrono::Duration::hours(1))
        .await
        .unwrap();
    assert_eq!(granted, again, "a second grant keeps the first");
    assert_eq!(
        service.credential(&viewer).await.unwrap().consent,
        Some(granted)
    );

    service.revoke_consent(&viewer, now()).await.unwrap();
    assert_eq!(service.consent(&viewer).await.unwrap(), None);
}

#[tokio::test]
async fn pins_show_only_what_the_person_can_still_open() {
    let gone = "8d6a1c2b-0000-4000-8000-000000000001".to_owned();
    let service = service_with(
        Limiter(Admission::Admitted),
        Access(HashSet::from([gone.clone()]), Some(AccessLevel::View), true),
    );
    service.pins.pin(&ava(), &gone, now()).await.unwrap();
    service
        .pin(&receipt(AccessLevel::View), now())
        .await
        .unwrap();

    let shown = service.pins(&ava()).await.unwrap();
    assert_eq!(
        shown
            .iter()
            .map(|pin| pin.document_id.as_str())
            .collect::<Vec<_>>(),
        vec![ARTIFACT]
    );

    service.unpin(&ava(), ARTIFACT).await.unwrap();
    assert!(service.pins(&ava()).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_full_rail_refuses_another_pin_but_not_one_already_there() {
    let service = service();
    for index in 0..MAX_RAIL_PINS {
        service
            .pins
            .pin(&ava(), &format!("other-{index}"), now())
            .await
            .unwrap();
    }
    let refused = service.pin(&receipt(AccessLevel::View), now()).await;
    assert!(matches!(refused, Err(ArtifactError::TooManyPins(_))));

    service.unpin(&ava(), "other-0").await.unwrap();
    service
        .pin(&receipt(AccessLevel::View), now())
        .await
        .unwrap();
    service
        .pin(&receipt(AccessLevel::View), now())
        .await
        .unwrap();
    assert_eq!(service.pins(&ava()).await.unwrap().len(), MAX_RAIL_PINS);
}

#[tokio::test]
async fn a_link_only_viewer_in_the_owners_organization_gets_view_and_never_use() {
    // No grant: only the artifact's link opens it, whatever level it claims.
    let service = service_with(
        Limiter(Admission::Admitted),
        Access(HashSet::new(), None, true),
    );
    for opened in [
        AccessLevel::View,
        AccessLevel::Comment,
        AccessLevel::Edit,
        AccessLevel::Owner,
    ] {
        let credential = service.credential(&receipt(opened)).await.unwrap();
        assert_eq!(credential.level, ViewerLevel::View);
        assert_eq!(credential.scope, CredentialScope::View);
    }
    let issued = service.issuer.issued.lock().unwrap().clone();
    assert!(
        issued
            .iter()
            .all(|(_, scope, _)| *scope == CredentialScope::View)
    );

    // They are asked for consent like any viewer.
    let viewer = receipt(AccessLevel::View);
    service
        .grant_consent(&viewer, BTreeSet::new(), now())
        .await
        .unwrap();
    assert!(service.credential(&viewer).await.unwrap().consent.is_some());
}

#[tokio::test]
async fn a_consent_adds_the_apps_each_grant_allows_and_refuses_a_malformed_one() {
    let service = service();
    let viewer = receipt(AccessLevel::Comment);

    service
        .grant_consent(&viewer, ["stripe".to_owned()].into(), now())
        .await
        .unwrap();
    let widened = service
        .grant_consent(&viewer, ["linear".to_owned()].into(), now())
        .await
        .unwrap();

    assert_eq!(
        widened.apps,
        BTreeSet::from(["linear".to_owned(), "stripe".to_owned()])
    );
    assert!(matches!(
        service
            .grant_consent(&viewer, ["Not A Slug".to_owned()].into(), now())
            .await,
        Err(ArtifactError::InvalidPage(_))
    ));
}

#[tokio::test]
async fn a_link_only_viewer_outside_the_owners_organization_is_a_visitor() {
    let service = service_with(
        Limiter(Admission::Admitted),
        Access(HashSet::new(), None, false),
    );
    let viewer = receipt(AccessLevel::View);
    assert!(matches!(
        service.credential(&viewer).await,
        Err(ArtifactError::LinkOnly)
    ));
    assert!(matches!(
        service.grant_consent(&viewer, BTreeSet::new(), now()).await,
        Err(ArtifactError::LinkOnly)
    ));
    assert!(service.issuer.issued.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_grant_to_someone_outside_the_owners_organization_still_works() {
    let service = service_with(
        Limiter(Admission::Admitted),
        Access(HashSet::new(), Some(AccessLevel::Comment), false),
    );
    let credential = service
        .credential(&receipt(AccessLevel::Comment))
        .await
        .unwrap();
    assert_eq!(credential.level, ViewerLevel::Use);
    assert_eq!(credential.scope, CredentialScope::Use);
}

#[tokio::test]
async fn a_link_never_raises_the_level_a_grant_gives() {
    // A public link that opens it for editing, over a grant to view.
    let service = service_with(
        Limiter(Admission::Admitted),
        Access(HashSet::new(), Some(AccessLevel::View), true),
    );
    let credential = service
        .credential(&receipt(AccessLevel::Edit))
        .await
        .unwrap();
    assert_eq!(credential.level, ViewerLevel::View);
    assert_eq!(credential.scope, CredentialScope::View);
}
