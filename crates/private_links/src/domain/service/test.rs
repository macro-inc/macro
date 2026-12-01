use super::{MAX_LINKS_PER_ITEM, PrivateLinkService};
use crate::domain::{
    models::{
        CreatePrivateLink, NewPrivateLink, PrivateLinkError, PrivateLinkTarget, PrivateLinkToken,
    },
    ports::{ItemAccess, PrivateLinkRepository},
};
use entity_access::domain::models::AccessError;
use macro_user_id::user_id::MacroUserIdStr;
use model_entity::EntityType;
use std::sync::{Arc, Mutex};

const DOCUMENT_ID: &str = "0190f5a4-0000-7000-8000-000000000001";
const DOCUMENT_PATH: &str = "/md/0190f5a4-0000-7000-8000-000000000001";

fn user(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(format!("macro|{email}")).expect("valid user id")
}

/// Links kept in memory.
#[derive(Clone, Default)]
struct MemoryLinks(Arc<Mutex<Vec<(PrivateLinkToken, PrivateLinkTarget)>>>);

impl PrivateLinkRepository for MemoryLinks {
    async fn find_token(
        &self,
        target: &PrivateLinkTarget,
    ) -> Result<Option<PrivateLinkToken>, PrivateLinkError> {
        let links = self.0.lock().expect("lock");
        Ok(links
            .iter()
            .find(|(_, stored)| stored == target)
            .map(|(token, _)| token.clone()))
    }

    async fn count_for_item(
        &self,
        entity_type: EntityType,
        entity_id: &str,
    ) -> Result<u64, PrivateLinkError> {
        let links = self.0.lock().expect("lock");
        let count = links
            .iter()
            .filter(|(_, target)| {
                target.entity_type == entity_type && target.entity_id == entity_id
            })
            .count();
        Ok(u64::try_from(count).expect("count fits"))
    }

    async fn insert(
        &self,
        link: &NewPrivateLink,
    ) -> Result<Option<PrivateLinkToken>, PrivateLinkError> {
        let mut links = self.0.lock().expect("lock");
        if links.iter().any(|(_, target)| *target == link.target) {
            return Ok(None);
        }
        links.push((link.token.clone(), link.target.clone()));
        Ok(Some(link.token.clone()))
    }

    async fn find(
        &self,
        token: &PrivateLinkToken,
    ) -> Result<Option<PrivateLinkTarget>, PrivateLinkError> {
        let links = self.0.lock().expect("lock");
        Ok(links
            .iter()
            .find(|(stored, _)| stored == token)
            .map(|(_, target)| target.clone()))
    }
}

/// Who can see the document without its public link; everyone else can see
/// it only through that link.
#[derive(Clone)]
struct Grants {
    /// People who can see it through Macro's own permissions.
    members: Vec<MacroUserIdStr<'static>>,
}

impl ItemAccess for Grants {
    async fn has_access_beyond_public_link(
        &self,
        user: &MacroUserIdStr<'static>,
        _: &str,
        _: EntityType,
    ) -> Result<bool, AccessError> {
        Ok(self.members.contains(user))
    }
}

fn service() -> PrivateLinkService<MemoryLinks, Grants> {
    PrivateLinkService::new(
        MemoryLinks::default(),
        Grants {
            members: vec![user("owner@test.example"), user("teammate@test.example")],
        },
    )
}

fn request(path: &str) -> CreatePrivateLink {
    CreatePrivateLink {
        entity_type: EntityType::Document,
        entity_id: DOCUMENT_ID.to_owned(),
        path: path.to_owned(),
    }
}

#[tokio::test]
async fn a_member_opens_a_link_another_member_made() {
    let service = service();
    let token = service
        .create(user("owner@test.example"), request(DOCUMENT_PATH))
        .await
        .expect("created");

    let path = service
        .resolve(user("teammate@test.example"), token.as_str())
        .await
        .expect("resolved");

    assert_eq!(path.as_str(), DOCUMENT_PATH);
}

#[tokio::test]
async fn someone_without_access_gets_what_a_missing_link_gets() {
    let service = service();
    let token = service
        .create(user("owner@test.example"), request(DOCUMENT_PATH))
        .await
        .expect("created");

    let outsider = service
        .resolve(user("outsider@test.example"), token.as_str())
        .await;
    let missing = service
        .resolve(user("outsider@test.example"), "AAAAAAAAAAAAAAAAAAAAAA")
        .await;

    assert!(matches!(outsider, Err(PrivateLinkError::NotFound)));
    assert!(matches!(missing, Err(PrivateLinkError::NotFound)));
}

#[tokio::test]
async fn a_public_link_does_not_open_a_private_link() {
    let service = service();
    let token = service
        .create(user("owner@test.example"), request(DOCUMENT_PATH))
        .await
        .expect("created");

    let result = service
        .resolve(user("outsider@test.example"), token.as_str())
        .await;

    assert!(matches!(result, Err(PrivateLinkError::NotFound)));
}

#[tokio::test]
async fn the_same_item_and_path_get_the_same_token() {
    let service = service();

    let first = service
        .create(user("owner@test.example"), request(DOCUMENT_PATH))
        .await
        .expect("created");
    let second = service
        .create(user("teammate@test.example"), request(DOCUMENT_PATH))
        .await
        .expect("created");

    assert_eq!(first, second);
}

#[tokio::test]
async fn only_someone_the_link_would_open_for_can_make_it() {
    // An outsider can see the document through its public link, but making
    // its link would tell them which item that token points at.
    let service = service();

    let result = service
        .create(user("outsider@test.example"), request(DOCUMENT_PATH))
        .await;

    assert!(matches!(result, Err(PrivateLinkError::Forbidden)));
}

#[tokio::test]
async fn a_path_to_another_page_is_refused() {
    let service = service();

    let result = service
        .create(user("owner@test.example"), request("/settings/api-keys"))
        .await;

    assert!(matches!(result, Err(PrivateLinkError::BadRequest(_))));
}

#[tokio::test]
async fn kinds_without_their_own_access_check_are_refused() {
    let service = service();

    let result = service
        .create(
            user("owner@test.example"),
            CreatePrivateLink {
                entity_type: EntityType::StaticFile,
                entity_id: DOCUMENT_ID.to_owned(),
                path: DOCUMENT_PATH.to_owned(),
            },
        )
        .await;

    assert!(matches!(result, Err(PrivateLinkError::BadRequest(_))));
}

#[tokio::test]
async fn an_item_has_a_bounded_number_of_links() {
    let service = service();
    for message in 0..MAX_LINKS_PER_ITEM {
        service
            .create(
                user("owner@test.example"),
                request(&format!("{DOCUMENT_PATH}?comment_id={message}")),
            )
            .await
            .expect("created");
    }

    let over = service
        .create(
            user("owner@test.example"),
            request(&format!("{DOCUMENT_PATH}?comment_id=over")),
        )
        .await;
    let existing = service
        .create(
            user("owner@test.example"),
            request(&format!("{DOCUMENT_PATH}?comment_id=0")),
        )
        .await;

    assert!(matches!(over, Err(PrivateLinkError::BadRequest(_))));
    assert!(existing.is_ok());
}
