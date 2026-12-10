use std::sync::{Arc, Mutex};

use crm_core::record_changes::{ChangedRecord, RecordChanges};
use entity_kind::{Entity, EntityType};
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use soup_realtime_core::models::{Patch, SharedAccess, SoupRealtimeMessage};
use soup_realtime_core::ports::{SoupRealtimePublisher, UserAccessExpander};
use soup_realtime_core::service::SoupRealtimeServiceImpl;
use tokio_util::task::TaskTracker;
use uuid::Uuid;

use super::SoupCrmRecordChanges;

fn viewer() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|viewer@example.com".to_string()).expect("valid user id")
}

/// Only `viewer` can see `record`; nothing else has an audience.
struct OneViewer {
    record: Entity<'static>,
}

impl UserAccessExpander for OneViewer {
    async fn expand_user_access(
        &self,
        entities: &[Entity<'static>],
    ) -> Result<Vec<SharedAccess>, Report> {
        Ok(entities
            .iter()
            .filter(|entity| **entity == self.record)
            .map(|entity| SharedAccess {
                entities: vec![entity.clone()],
                users: vec![viewer()],
            })
            .collect())
    }

    async fn current_accessors(
        &self,
        _entity: &Entity<'static>,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        Ok(Vec::new())
    }
}

#[derive(Clone, Default)]
struct Recorded(Arc<Mutex<Vec<SoupRealtimeMessage>>>);

impl SoupRealtimePublisher for Recorded {
    async fn publish(&self, message: SoupRealtimeMessage) -> Result<(), Report> {
        self.0.lock().expect("recorded lock").push(message);
        Ok(())
    }
}

async fn published_for(record: ChangedRecord, entity: Entity<'static>) -> Vec<SoupRealtimeMessage> {
    let published = Recorded::default();
    let tasks = TaskTracker::new();
    let changes = SoupCrmRecordChanges::new(
        Arc::new(SoupRealtimeServiceImpl::new(
            OneViewer { record: entity },
            published.clone(),
        )),
        tasks.clone(),
    );

    changes.record_changed(record);
    tasks.close();
    tasks.wait().await;

    published.0.lock().expect("recorded lock").clone()
}

#[tokio::test]
async fn a_changed_contact_reaches_the_people_who_can_see_it() {
    let id = Uuid::from_u128(1);
    let contact = EntityType::CrmContact.with_entity_string(id.to_string());

    let published = published_for(ChangedRecord::Contact(id), contact.clone()).await;

    assert_eq!(
        published,
        vec![SoupRealtimeMessage::new(viewer(), Patch::Updated(contact))]
    );
}

#[tokio::test]
async fn a_changed_company_reaches_the_people_who_can_see_it() {
    let id = Uuid::from_u128(2);
    let company = EntityType::CrmCompany.with_entity_string(id.to_string());

    let published = published_for(ChangedRecord::Company(id), company.clone()).await;

    assert_eq!(
        published,
        vec![SoupRealtimeMessage::new(viewer(), Patch::Updated(company))]
    );
}
