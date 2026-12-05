use super::*;
use crate::models::Action;
use crate::models::Actor;
use crate::models::RecordedAction;
use crate::overview::DayCount;
use crate::overview::EntityRank;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

const VIEWER: &str = "macro|viewer@example.com";

fn records() -> Vec<ActivityRecord> {
    [
        EntityType::CrmCompany,
        EntityType::CrmContact,
        EntityType::CrmPipeline,
        EntityType::Document,
        EntityType::Initiative,
    ]
    .into_iter()
    .enumerate()
    .map(|(index, kind)| ActivityRecord {
        id: Uuid::from_u128(index as u128 + 1),
        actor: Actor::new_from_user(MacroUserIdStr::parse_from_str(VIEWER).unwrap()),
        subject_id: VIEWER.to_owned(),
        entity_type: kind,
        entity_id: format!("record-{index}"),
        action: RecordedAction::Known(Action::Edited),
        occurred_at: Utc::now(),
        agent_correlation_id: None,
        agent_verb: None,
    })
    .collect()
}

struct Reads(Vec<ActivityRecord>);
impl ActivityReads for Reads {
    type Err = std::io::Error;
    async fn subject_feed(
        &self,
        _: &str,
        cursor: Option<(DateTime<Utc>, Uuid)>,
        _: NonZeroU32,
    ) -> Result<ActivityFeedPage, Self::Err> {
        Ok(ActivityFeedPage {
            records: self.0.clone(),
            next: cursor,
        })
    }
    async fn teammate_feed(
        &self,
        viewer: &str,
        cursor: Option<(DateTime<Utc>, Uuid)>,
        limit: NonZeroU32,
    ) -> Result<ActivityFeedPage, Self::Err> {
        self.subject_feed(viewer, cursor, limit).await
    }
    async fn subject_activity_range(
        &self,
        _: &str,
        _: DateTime<Utc>,
        _: DateTime<Utc>,
        _: NonZeroU32,
    ) -> Result<ActivityRange, Self::Err> {
        Ok(ActivityRange {
            records: self.0.clone(),
            truncated: true,
        })
    }
    async fn subject_overview(
        &self,
        _: &str,
        window: ActivityWindow,
    ) -> Result<ActivityOverview, Self::Err> {
        let day = window.start;
        Ok(ActivityOverview::new(
            window,
            vec![DayCount {
                day,
                count: 5.try_into().unwrap(),
            }],
            self.0
                .clone()
                .into_iter()
                .map(|row| EntityRank {
                    entity_type: row.entity_type,
                    entity_id: row.entity_id,
                    count: 1.try_into().unwrap(),
                })
                .collect(),
        )
        .unwrap())
    }
    async fn entity_activity(
        &self,
        _viewer: &macro_user_id::user_id::MacroUserIdStr<'_>,
        keys: &[(EntityType, String)],
        _: u32,
    ) -> Result<EntityActivityMap, Self::Err> {
        Ok(keys
            .iter()
            .cloned()
            .map(|key| {
                let rows = self
                    .0
                    .iter()
                    .filter(|row| (row.entity_type, row.entity_id.clone()) == key)
                    .cloned()
                    .collect();
                (key, rows)
            })
            .collect())
    }
}

#[derive(Clone, Default)]
struct Access {
    allowed: Arc<AtomicBool>,
    checked: Arc<Mutex<Vec<EntityType>>>,
    fail: Arc<AtomicBool>,
}
impl ActivityAudienceExpander for Access {
    type Err = std::io::Error;
    async fn entity_audience(
        &self,
        _: EntityType,
        _: &str,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Self::Err> {
        unreachable!("page reads use the batch port")
    }
    async fn visible_entities(
        &self,
        _: &MacroUserIdStr<'_>,
        keys: &[(EntityType, String)],
    ) -> Result<HashSet<(EntityType, String)>, Self::Err> {
        self.checked
            .lock()
            .unwrap()
            .extend(keys.iter().map(|(kind, _)| *kind));
        if self.fail.load(Ordering::Relaxed) {
            return Err(std::io::Error::other("access unavailable"));
        }
        Ok(keys
            .iter()
            .filter(|(kind, _)| {
                *kind == EntityType::Initiative || self.allowed.load(Ordering::Relaxed)
            })
            .cloned()
            .collect())
    }
}

#[tokio::test]
async fn member_revocation_and_regrant_filter_every_personal_activity_surface() {
    let access = Access::default();
    let reads = VisibleActivityReads::new(Reads(records()), access.clone(), Arc::new(Definitions));
    let cursor = Some((Utc::now(), Uuid::now_v7()));
    let limit = NonZeroU32::new(100).unwrap();
    let day = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    for allowed in [true, false, true] {
        access.allowed.store(allowed, Ordering::Relaxed);
        let expected = if allowed { 5 } else { 2 };
        let personal = reads.subject_feed(VIEWER, cursor, limit).await.unwrap();
        assert_eq!(personal.records.len(), expected);
        assert_eq!(personal.next, cursor);
        access.checked.lock().unwrap().clear();
        let teammates = reads.teammate_feed(VIEWER, cursor, limit).await.unwrap();
        assert_eq!(teammates.records.len(), expected);
        assert_eq!(teammates.next, cursor);
        assert!(
            !access
                .checked
                .lock()
                .unwrap()
                .contains(&EntityType::Initiative)
        );
        let range = reads
            .subject_activity_range(VIEWER, Utc::now(), Utc::now(), limit)
            .await
            .unwrap();
        assert_eq!(range.records.len(), expected);
        assert!(range.truncated);
        let window = ActivityWindow::new(chrono_tz::UTC, day, day.succ_opt().unwrap()).unwrap();
        let overview = reads.subject_overview(VIEWER, window).await.unwrap();
        assert_eq!(overview.top_entities.len(), expected);
        assert_eq!(overview.total(), 5);
    }
    access.fail.store(true, Ordering::Relaxed);
    assert!(reads.subject_feed(VIEWER, cursor, limit).await.is_err());
}

#[tokio::test]
async fn personal_property_history_is_visible_only_to_its_owner() {
    let private = Uuid::from_u128(0x101);
    let shared = Uuid::from_u128(0x102);
    let rows = [private, shared]
        .into_iter()
        .map(|property| {
            let mut record = records().remove(3);
            record.id = property;
            record.action = RecordedAction::Known(Action::PropertyChanged(crate::PropertyChange {
                property: property.to_string(),
                from: Some(serde_json::json!("previous value")),
                to: Some(serde_json::json!("current value")),
            }));
            record
        })
        .collect();
    let access = Access::default();
    access.allowed.store(true, Ordering::Relaxed);
    let reads = VisibleActivityReads::new(Reads(rows), access, Arc::new(Definitions));
    let limit = NonZeroU32::new(100).unwrap();
    let cursor = Some((Utc::now(), Uuid::now_v7()));
    let owner = reads.subject_feed(VIEWER, cursor, limit).await.unwrap();
    assert_eq!(owner.records.len(), 2);
    let RecordedAction::Known(Action::PropertyChanged(change)) = &owner.records[0].action else {
        panic!("owner must retain the property change");
    };
    assert_eq!(change.to, Some(serde_json::json!("current value")));
    let teammate = reads
        .teammate_feed("macro|teammate@example.com", cursor, limit)
        .await
        .unwrap();
    assert_eq!(teammate.records.len(), 1, "private property history leaked");
    assert_eq!(teammate.records[0].id, shared);
    assert_eq!(teammate.next, cursor);
}

struct Definitions;
impl ActivityPropertyVisibility for Definitions {
    fn visible_properties<'a>(
        &'a self,
        viewer: Option<&'a model_owner::Owner>,
        ids: &'a [Uuid],
    ) -> super::super::property_visibility::PropertyVisibilityFuture<'a> {
        Box::pin(async move {
            let owner =
                matches!(viewer, Some(model_owner::Owner::User(user)) if user.as_ref() == VIEWER);
            Ok(ids
                .iter()
                .copied()
                .filter(|id| owner || *id == Uuid::from_u128(0x102))
                .collect())
        })
    }
}

#[tokio::test]
async fn personal_properties_are_filtered_from_entity_edges_and_agent_ranges() {
    let private = Uuid::from_u128(0x101);
    let shared = Uuid::from_u128(0x102);
    let rows: Vec<_> = records()
        .into_iter()
        .flat_map(|row| {
            [private, shared].into_iter().map(move |property| {
                let mut row = row.clone();
                row.action =
                    RecordedAction::Known(Action::PropertyChanged(crate::PropertyChange {
                        property: property.to_string(),
                        from: Some(serde_json::json!("old private text")),
                        to: Some(serde_json::json!(["option-id"])),
                    }));
                row
            })
        })
        .collect();
    let keys: Vec<_> = records()
        .into_iter()
        .map(|row| (row.entity_type, row.entity_id))
        .collect();
    let access = Access::default();
    access.allowed.store(true, Ordering::Relaxed);
    let reads = VisibleActivityReads::new(Reads(rows), access, Arc::new(Definitions));
    for (viewer, expected) in [(VIEWER, 2), ("macro|teammate@example.com", 1)] {
        let user = MacroUserIdStr::parse_from_str(viewer).unwrap();
        let edges = reads.entity_activity(&user, &keys, 100).await.unwrap();
        assert_eq!(edges.len(), keys.len());
        for rows in edges.values() {
            assert_eq!(rows.len(), expected);
            for row in rows {
                let RecordedAction::Known(Action::PropertyChanged(change)) = &row.action else {
                    panic!("missing change")
                };
                if expected == 1 {
                    assert_eq!(change.property, shared.to_string());
                }
                assert!(change.from.is_some() && change.to.is_some());
            }
        }
        let range = reads
            .subject_activity_range(
                viewer,
                Utc::now(),
                Utc::now(),
                NonZeroU32::new(100).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(range.records.len(), keys.len() * expected);
        assert!(range.truncated);
    }
}

#[tokio::test]
async fn malformed_property_history_fails_closed() {
    let mut malformed = records().remove(3);
    malformed.action = RecordedAction::Known(Action::PropertyChanged(crate::PropertyChange {
        property: "not-a-definition-id".into(),
        from: None,
        to: Some(serde_json::json!("private text")),
    }));
    let mut undecodable = malformed.clone();
    undecodable.action = RecordedAction::Unknown {
        tag: "property_changed".into(),
        payload: Some(serde_json::json!({"to":"private text"})),
    };
    let reads = VisibleActivityReads::new(
        Reads(vec![malformed, undecodable]),
        Access::default(),
        Arc::new(Definitions),
    );
    assert!(
        reads
            .subject_feed(VIEWER, None, NonZeroU32::new(10).unwrap())
            .await
            .unwrap()
            .records
            .is_empty()
    );
}
