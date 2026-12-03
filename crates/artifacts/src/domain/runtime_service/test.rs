use std::collections::{HashMap, HashSet};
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
    Admission, CREDENTIAL_LIFETIME, CredentialScope, HomeWidget, IssuedCredential,
    MAX_HOME_WIDGETS, MAX_RAIL_PINS, RailPin, ViewerConsent, ViewerLevel, WidgetSettings,
};
use crate::domain::runtime_ports::{
    ArtifactAccess, CredentialIssuer, CredentialLimiter, HomeWidgets, RailPins, ViewerConsents,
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
        Ok(self.0.lock().unwrap().get(document_id).copied())
    }

    async fn grant(
        &self,
        document_id: &str,
        _user: &MacroUserIdStr<'static>,
        now: DateTime<Utc>,
    ) -> Result<ViewerConsent, ArtifactError> {
        Ok(*self
            .0
            .lock()
            .unwrap()
            .entry(document_id.to_owned())
            .or_insert(ViewerConsent { granted_at: now }))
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

#[derive(Default)]
struct Widgets(Mutex<Vec<HomeWidget>>);

impl HomeWidgets for Widgets {
    async fn list(
        &self,
        _user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<HomeWidget>, ArtifactError> {
        Ok(self.0.lock().unwrap().clone())
    }

    async fn add(
        &self,
        _user: &MacroUserIdStr<'static>,
        document_id: &str,
        settings: &WidgetSettings,
        now: DateTime<Utc>,
    ) -> Result<(), ArtifactError> {
        let mut widgets = self.0.lock().unwrap();
        if !widgets
            .iter()
            .any(|widget| widget.document_id == document_id)
        {
            widgets.push(HomeWidget {
                document_id: document_id.to_owned(),
                name: document_id.to_owned(),
                owner_id: "macro|ava@example.com".to_owned(),
                settings: settings.clone(),
                added_at: now,
            });
        }
        Ok(())
    }

    async fn update(
        &self,
        _user: &MacroUserIdStr<'static>,
        document_id: &str,
        settings: &WidgetSettings,
    ) -> Result<bool, ArtifactError> {
        let mut widgets = self.0.lock().unwrap();
        let widget = widgets
            .iter_mut()
            .find(|widget| widget.document_id == document_id);
        Ok(match widget {
            Some(widget) => {
                widget.settings = settings.clone();
                true
            }
            None => false,
        })
    }

    async fn remove(
        &self,
        _user: &MacroUserIdStr<'static>,
        document_id: &str,
    ) -> Result<(), ArtifactError> {
        self.0
            .lock()
            .unwrap()
            .retain(|widget| widget.document_id != document_id);
        Ok(())
    }

    async fn reorder(
        &self,
        _user: &MacroUserIdStr<'static>,
        document_ids: &[String],
    ) -> Result<(), ArtifactError> {
        self.0.lock().unwrap().sort_by_key(|widget| {
            document_ids
                .iter()
                .position(|id| id == &widget.document_id)
                .unwrap_or(document_ids.len())
        });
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

type Service = ArtifactRuntimeService<Issuer, Limiter, Consents, Pins, Widgets, Access>;

fn service() -> Service {
    service_with(Limiter(Admission::Admitted), Access::default())
}

fn service_with(limiter: Limiter, access: Access) -> Service {
    ArtifactRuntimeService::new(
        Issuer::default(),
        limiter,
        Consents::default(),
        Pins::default(),
        Widgets::default(),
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

    let granted = service.grant_consent(&viewer, now()).await.unwrap();
    let again = service
        .grant_consent(&viewer, now() + chrono::Duration::hours(1))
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
    service.grant_consent(&viewer, now()).await.unwrap();
    assert!(service.credential(&viewer).await.unwrap().consent.is_some());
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
        service.grant_consent(&viewer, now()).await,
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

fn widget_receipt(document_id: &str) -> EntityAccessReceipt<ViewAccessLevel> {
    EntityAccessReceipt::try_new(
        EntityAccessAuth::Authenticated(ava()),
        Entity {
            entity_id: document_id.to_owned(),
            entity_type: EntityType::Document,
        },
        EntityPermission::AccessLevel {
            access_level: AccessLevel::View,
        },
    )
    .unwrap()
}

fn settings(scene: Option<&str>, props: serde_json::Value, height: Option<u32>) -> WidgetSettings {
    let serde_json::Value::Object(props) = props else {
        panic!("props are an object");
    };
    WidgetSettings::new(scene.map(str::to_owned), props, height).unwrap()
}

#[tokio::test]
async fn home_holds_at_most_six_widgets_of_artifacts_the_person_can_open() {
    // The first one is no longer open to them: it stays stored, hidden, and
    // leaves room for another.
    let hidden = "0190f5a0-0000-7000-8000-000000000100".to_owned();
    let service = service_with(
        Limiter(Admission::Admitted),
        Access(
            HashSet::from([hidden.clone()]),
            Some(AccessLevel::View),
            true,
        ),
    );
    service
        .add_home_widget(&widget_receipt(&hidden), WidgetSettings::default(), now())
        .await
        .unwrap();
    let ids = (0..MAX_HOME_WIDGETS)
        .map(|index| format!("0190f5a0-0000-7000-8000-{index:012}"))
        .collect::<Vec<_>>();
    for id in &ids {
        service
            .add_home_widget(&widget_receipt(id), WidgetSettings::default(), now())
            .await
            .unwrap();
    }

    let shown = service.home_widgets(&ava()).await.unwrap();
    assert_eq!(
        shown
            .iter()
            .map(|widget| widget.document_id.clone())
            .collect::<Vec<_>>(),
        ids
    );
    assert!(matches!(
        service
            .add_home_widget(
                &widget_receipt("0190f5a0-0000-7000-8000-000000000200"),
                WidgetSettings::default(),
                now(),
            )
            .await,
        Err(ArtifactError::TooManyHomeWidgets(MAX_HOME_WIDGETS))
    ));

    // Adding one already there keeps it as it is, even on a full Home.
    service
        .add_home_widget(
            &widget_receipt(&ids[0]),
            settings(Some("week"), serde_json::json!({}), None),
            now(),
        )
        .await
        .unwrap();
    let first = service.home_widgets(&ava()).await.unwrap().remove(0);
    assert_eq!(first.settings, WidgetSettings::default());
    assert_eq!(
        service.widgets.0.lock().unwrap().len(),
        MAX_HOME_WIDGETS + 1
    );
}

#[tokio::test]
async fn only_a_signed_in_person_adds_a_widget() {
    let service = service();
    let bot = receipt_with(EntityAccessAuth::Unauthenticated, AccessLevel::View);
    assert!(
        service
            .add_home_widget(&bot, WidgetSettings::default(), now())
            .await
            .is_err()
    );
    assert!(service.widgets.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_late_settings_save_never_brings_back_a_removed_widget() {
    let service = service();
    service
        .add_home_widget(
            &receipt(AccessLevel::View),
            WidgetSettings::default(),
            now(),
        )
        .await
        .unwrap();
    let saved = settings(
        Some("week"),
        serde_json::json!({"project": "p1", "days": 7}),
        Some(240),
    );
    service
        .update_home_widget(&ava(), ARTIFACT, saved.clone())
        .await
        .unwrap();
    assert_eq!(
        service.home_widgets(&ava()).await.unwrap()[0].settings,
        saved
    );

    service.remove_home_widget(&ava(), ARTIFACT).await.unwrap();
    assert!(matches!(
        service.update_home_widget(&ava(), ARTIFACT, saved).await,
        Err(ArtifactError::NotFound)
    ));
    assert!(service.home_widgets(&ava()).await.unwrap().is_empty());
}

#[tokio::test]
async fn an_order_names_each_widget_once() {
    let service = service();
    let twice = vec![ARTIFACT.to_owned(), ARTIFACT.to_owned()];
    assert!(matches!(
        service.reorder_home_widgets(&ava(), twice).await,
        Err(ArtifactError::InvalidRequest(_))
    ));
}

#[test]
fn widget_settings_hold_a_scene_id_flat_props_and_a_bounded_height() {
    let props = |value: serde_json::Value| {
        let serde_json::Value::Object(props) = value else {
            panic!("props are an object");
        };
        props
    };
    assert!(
        WidgetSettings::new(
            Some("Week View".to_owned()),
            props(serde_json::json!({})),
            None
        )
        .is_err()
    );
    assert!(WidgetSettings::new(None, props(serde_json::json!({"items": [1]})), None).is_err());
    assert!(WidgetSettings::new(None, props(serde_json::json!({"gone": null})), None).is_err());
    assert!(WidgetSettings::new(None, props(serde_json::json!({"bad name": 1})), None).is_err());
    assert!(
        WidgetSettings::new(
            None,
            props(serde_json::json!({"note": "x".repeat(2001)})),
            None
        )
        .is_err()
    );
    assert!(WidgetSettings::new(None, props(serde_json::json!({})), Some(0)).is_err());
    assert!(WidgetSettings::new(None, props(serde_json::json!({})), Some(4097)).is_err());
    assert!(
        WidgetSettings::new(
            Some("week".to_owned()),
            props(serde_json::json!({"project": "p1", "days": 7, "compact": true})),
            Some(480),
        )
        .is_ok()
    );
}
