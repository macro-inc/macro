use super::*;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
#[error("unavailable")]
struct Unavailable;

struct Inboxes(Option<Vec<Uuid>>);

impl LookedAtInboxes for Inboxes {
    type Err = Unavailable;
    async fn gmail_inboxes(&self, _: &MacroUserIdStr<'static>) -> Result<Vec<Uuid>, Unavailable> {
        self.0.clone().ok_or(Unavailable)
    }
}

/// Each inbox's window: free, taken, or unreadable when absent.
struct Window {
    windows: HashMap<Uuid, bool>,
    released: Mutex<Vec<Uuid>>,
}

impl LabelCatalogWindow for Window {
    type Err = Unavailable;
    async fn reserve(&self, link_id: Uuid, every: Duration) -> Result<bool, Unavailable> {
        assert_eq!(every, CATALOG_REFRESH_EVERY);
        self.windows.get(&link_id).copied().ok_or(Unavailable)
    }

    async fn release(&self, link_id: Uuid) -> Result<(), Unavailable> {
        self.released.lock().unwrap().push(link_id);
        Ok(())
    }
}

#[derive(Default)]
struct Requests {
    refused: HashSet<Uuid>,
    queued: Mutex<Vec<Uuid>>,
}

impl LabelCatalogRequests for Requests {
    type Err = Unavailable;
    async fn request(&self, link_id: Uuid) -> Result<(), Unavailable> {
        if self.refused.contains(&link_id) {
            return Err(Unavailable);
        }
        self.queued.lock().unwrap().push(link_id);
        Ok(())
    }
}

fn viewer() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|viewer@example.com").unwrap()
}

fn service(
    inboxes: Option<Vec<Uuid>>,
    window: HashMap<Uuid, bool>,
    requests: Requests,
) -> LabelCatalogLookService<Inboxes, Window, Requests> {
    LabelCatalogLookService {
        inboxes: Inboxes(inboxes),
        window: Window {
            windows: window,
            released: Mutex::default(),
        },
        requests,
    }
}

#[tokio::test]
async fn a_look_asks_for_a_read_of_each_inbox_whose_window_has_passed() {
    let (due, fresh, also_due) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let look = service(
        Some(vec![due, fresh, also_due]),
        HashMap::from([(due, true), (fresh, false), (also_due, true)]),
        Requests::default(),
    );

    look.look(&viewer()).await.unwrap();

    assert_eq!(*look.requests.queued.lock().unwrap(), vec![due, also_due]);
}

#[tokio::test]
async fn an_inbox_that_cannot_be_asked_for_leaves_the_others_asked() {
    let (unreadable, refused, due) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let look = service(
        Some(vec![unreadable, refused, due]),
        HashMap::from([(refused, true), (due, true)]),
        Requests {
            refused: HashSet::from([refused]),
            ..Requests::default()
        },
    );

    look.look(&viewer()).await.unwrap();

    assert_eq!(*look.requests.queued.lock().unwrap(), vec![due]);
}

#[tokio::test]
async fn a_read_that_cannot_be_queued_is_given_back_for_the_next_look() {
    let (refused, due) = (Uuid::now_v7(), Uuid::now_v7());
    let look = service(
        Some(vec![refused, due]),
        HashMap::from([(refused, true), (due, true)]),
        Requests {
            refused: HashSet::from([refused]),
            ..Requests::default()
        },
    );

    look.look(&viewer()).await.unwrap();

    assert_eq!(*look.window.released.lock().unwrap(), vec![refused]);
}

#[tokio::test]
async fn a_look_fails_only_when_the_inboxes_cannot_be_listed() {
    let look = service(None, HashMap::new(), Requests::default());

    assert_eq!(
        look.look(&viewer()).await,
        Err(LabelCatalogLookError::InboxesUnavailable)
    );
    assert!(look.requests.queued.lock().unwrap().is_empty());
}
