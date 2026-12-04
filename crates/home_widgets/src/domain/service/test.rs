use std::collections::HashSet;
use std::sync::Mutex;

use chrono::{DateTime, TimeZone, Utc};
use entity_access::domain::models::{
    Entity, EntityAccessAuth, EntityAccessReceipt, EntityPermission,
};
use macro_user_id::user_id::MacroUserIdStr;
use model_entity::EntityType;
use models_permissions::share_permission::access_level::{AccessLevel, ViewAccessLevel};
use uuid::Uuid;

use super::*;
use crate::domain::models::WidgetSize;

const NOTE: &str = "0190f5a0-0000-7000-8000-000000000011";
const DATABASE: &str = "0190f5a0-0000-7000-8000-000000000012";

fn ava() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|ava@example.com".to_owned()).unwrap()
}

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, 12, 0, 0).unwrap()
}

fn receipt_with(
    auth: EntityAccessAuth,
    entity_type: EntityType,
    entity_id: &str,
) -> EntityAccessReceipt<ViewAccessLevel> {
    EntityAccessReceipt::try_new(
        auth,
        Entity {
            entity_id: entity_id.to_owned(),
            entity_type,
        },
        EntityPermission::AccessLevel {
            access_level: AccessLevel::View,
        },
    )
    .unwrap()
}

fn receipt(entity_type: EntityType, entity_id: &str) -> EntityAccessReceipt<ViewAccessLevel> {
    receipt_with(
        EntityAccessAuth::Authenticated(ava()),
        entity_type,
        entity_id,
    )
}

fn settings(scene: Option<&str>, props: serde_json::Value, height: Option<u32>) -> WidgetSettings {
    let serde_json::Value::Object(props) = props else {
        panic!("props are an object");
    };
    WidgetSettings::new(scene.map(str::to_owned), props, height).unwrap()
}

#[derive(Default)]
struct Store(Mutex<Vec<HomeWidget>>);

impl HomeWidgetStore for Store {
    async fn list(
        &self,
        _user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<HomeWidget>, HomeWidgetError> {
        Ok(self.0.lock().unwrap().clone())
    }

    async fn add(
        &self,
        _user: &MacroUserIdStr<'static>,
        item: &WidgetItem,
        settings: &WidgetSettings,
        now: DateTime<Utc>,
    ) -> Result<(), HomeWidgetError> {
        let mut widgets = self.0.lock().unwrap();
        if !widgets.iter().any(|widget| &widget.item == item) {
            widgets.push(HomeWidget {
                item: item.clone(),
                name: item.id(),
                owner_id: "macro|ava@example.com".to_owned(),
                file_type: None,
                settings: settings.clone(),
                added_at: now,
            });
        }
        Ok(())
    }

    async fn update(
        &self,
        _user: &MacroUserIdStr<'static>,
        item_id: &str,
        settings: &WidgetSettings,
    ) -> Result<bool, HomeWidgetError> {
        let mut widgets = self.0.lock().unwrap();
        let widget = widgets
            .iter_mut()
            .find(|widget| widget.item.id() == item_id);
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
        item_id: &str,
    ) -> Result<(), HomeWidgetError> {
        self.0
            .lock()
            .unwrap()
            .retain(|widget| widget.item.id() != item_id);
        Ok(())
    }

    async fn reorder(
        &self,
        _user: &MacroUserIdStr<'static>,
        item_ids: &[String],
    ) -> Result<(), HomeWidgetError> {
        self.0.lock().unwrap().sort_by_key(|widget| {
            item_ids
                .iter()
                .position(|id| id == &widget.item.id())
                .unwrap_or(item_ids.len())
        });
        Ok(())
    }
}

/// Every item but those it hides is open to the person.
#[derive(Default)]
struct Access(HashSet<WidgetItem>);

impl WidgetAccess for Access {
    async fn openable(
        &self,
        _user: &MacroUserIdStr<'static>,
        _org_id: Option<i64>,
        items: &[WidgetItem],
    ) -> Result<HashSet<WidgetItem>, HomeWidgetError> {
        Ok(items
            .iter()
            .filter(|item| !self.0.contains(item))
            .cloned()
            .collect())
    }
}

fn service() -> HomeWidgetsService<Store, Access> {
    HomeWidgetsService::new(Store::default(), Access::default())
}

#[tokio::test]
async fn home_shows_documents_and_databases_alike() {
    let service = service();
    service
        .add(
            &receipt(EntityType::Document, NOTE),
            None,
            WidgetSettings::default(),
            now(),
        )
        .await
        .unwrap();
    service
        .add(
            &receipt(EntityType::Database, DATABASE),
            None,
            WidgetSettings::default(),
            now(),
        )
        .await
        .unwrap();

    let shown = service.list(&ava(), None).await.unwrap();
    assert_eq!(
        shown
            .iter()
            .map(|widget| widget.item.clone())
            .collect::<Vec<_>>(),
        vec![
            WidgetItem::Document(NOTE.to_owned()),
            WidgetItem::Database(Uuid::parse_str(DATABASE).unwrap()),
        ]
    );
}

#[tokio::test]
async fn home_shows_no_other_kind_of_item() {
    let service = service();
    assert!(matches!(
        service
            .add(
                &receipt(EntityType::Chat, NOTE),
                None,
                WidgetSettings::default(),
                now()
            )
            .await,
        Err(HomeWidgetError::UnsupportedItem)
    ));
    assert!(matches!(
        service
            .add(
                &receipt(EntityType::Database, "not-a-uuid"),
                None,
                WidgetSettings::default(),
                now()
            )
            .await,
        Err(HomeWidgetError::InvalidRequest(_))
    ));
    assert!(service.store.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn home_holds_at_most_six_widgets_of_items_the_person_can_open() {
    // The first one is no longer open to them: it stays stored, hidden, and
    // leaves room for another.
    let hidden = "0190f5a0-0000-7000-8000-000000000100".to_owned();
    let service = HomeWidgetsService::new(
        Store::default(),
        Access(HashSet::from([WidgetItem::Document(hidden.clone())])),
    );
    service
        .add(
            &receipt(EntityType::Document, &hidden),
            None,
            WidgetSettings::default(),
            now(),
        )
        .await
        .unwrap();
    let ids = (0..MAX_HOME_WIDGETS)
        .map(|index| format!("0190f5a0-0000-7000-8000-{index:012}"))
        .collect::<Vec<_>>();
    for (index, id) in ids.iter().enumerate() {
        let entity_type = if index % 2 == 0 {
            EntityType::Document
        } else {
            EntityType::Database
        };
        service
            .add(
                &receipt(entity_type, id),
                None,
                WidgetSettings::default(),
                now(),
            )
            .await
            .unwrap();
    }

    let shown = service.list(&ava(), None).await.unwrap();
    assert_eq!(
        shown
            .iter()
            .map(|widget| widget.item.id())
            .collect::<Vec<_>>(),
        ids
    );
    assert!(matches!(
        service
            .add(
                &receipt(EntityType::Document, "0190f5a0-0000-7000-8000-000000000200"),
                None,
                WidgetSettings::default(),
                now(),
            )
            .await,
        Err(HomeWidgetError::TooMany(MAX_HOME_WIDGETS))
    ));

    // Adding one already there keeps it as it is, even on a full Home.
    service
        .add(
            &receipt(EntityType::Document, &ids[0]),
            None,
            settings(Some("week"), serde_json::json!({}), None),
            now(),
        )
        .await
        .unwrap();
    let first = service.list(&ava(), None).await.unwrap().remove(0);
    assert_eq!(first.settings, WidgetSettings::default());
    assert_eq!(service.store.0.lock().unwrap().len(), MAX_HOME_WIDGETS + 1);
}

#[tokio::test]
async fn only_a_signed_in_person_adds_a_widget() {
    let service = service();
    let bot = receipt_with(
        EntityAccessAuth::Unauthenticated,
        EntityType::Document,
        NOTE,
    );
    assert!(matches!(
        service
            .add(&bot, None, WidgetSettings::default(), now())
            .await,
        Err(HomeWidgetError::PersonOnly)
    ));
    assert!(service.store.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_late_settings_save_never_brings_back_a_removed_widget() {
    let service = service();
    service
        .add(
            &receipt(EntityType::Database, DATABASE),
            None,
            WidgetSettings::default(),
            now(),
        )
        .await
        .unwrap();
    let saved = settings(None, serde_json::json!({}), Some(240));
    service
        .update(&ava(), DATABASE, saved.clone())
        .await
        .unwrap();
    assert_eq!(service.list(&ava(), None).await.unwrap()[0].settings, saved);

    service.remove(&ava(), DATABASE).await.unwrap();
    assert!(matches!(
        service.update(&ava(), DATABASE, saved).await,
        Err(HomeWidgetError::NotFound)
    ));
    assert!(service.list(&ava(), None).await.unwrap().is_empty());
}

#[tokio::test]
async fn an_order_names_each_widget_once() {
    let service = service();
    let twice = vec![NOTE.to_owned(), NOTE.to_owned()];
    assert!(matches!(
        service.reorder(&ava(), twice).await,
        Err(HomeWidgetError::InvalidRequest(_))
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

#[test]
fn a_widget_spans_whole_cells_within_the_grid() {
    assert!(WidgetSize::new(0, 4).is_err());
    assert!(WidgetSize::new(5, 4).is_err());
    assert!(WidgetSize::new(2, 1).is_err());
    assert!(WidgetSize::new(2, 13).is_err());
    let size = WidgetSize::new(4, 12).unwrap();
    assert_eq!((size.columns(), size.rows()), (4, 12));
    assert_eq!(
        WidgetSettings::default()
            .with_size(Some(WidgetSize::new(1, 2).unwrap()))
            .size(),
        Some(WidgetSize::new(1, 2).unwrap())
    );
}
