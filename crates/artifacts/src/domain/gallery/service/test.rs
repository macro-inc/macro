use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use chrono::{TimeZone, Utc};
use entity_access::domain::models::EntityType;
use macro_user_id::user_id::MacroUserIdStr;

use super::*;
use crate::domain::gallery::models::TeamShare;

const DOCUMENT: &str = "0190f5a0-0000-7000-8000-000000000001";
const OTHER: &str = "0190f5a0-0000-7000-8000-000000000002";

fn team() -> uuid::Uuid {
    uuid::Uuid::parse_str("0190f5a0-0000-7000-8000-0000000000aa").unwrap()
}

fn ava() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|ava@example.com".to_owned()).unwrap()
}

fn ben() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|ben@example.com".to_owned()).unwrap()
}

/// Everything the fakes share: listings, the team's share, and who can open
/// what.
#[derive(Default)]
struct World {
    listings: HashMap<String, GalleryListing>,
    team_id: Option<uuid::Uuid>,
    team_level: Option<AccessLevel>,
    /// The levels set, in order.
    shares_set: Vec<Option<AccessLevel>>,
    fail_share: bool,
    entries: Vec<GalleryEntry>,
    openable: HashSet<String>,
}

#[derive(Clone, Default)]
struct Fakes(Arc<Mutex<World>>);

impl GalleryListings for Fakes {
    async fn listing(&self, document_id: &str) -> Result<GalleryListing, ArtifactError> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .listings
            .get(document_id)
            .copied()
            .unwrap_or_default())
    }

    async fn set_listing(
        &self,
        document_id: &str,
        listing: GalleryListing,
    ) -> Result<(), ArtifactError> {
        self.0
            .lock()
            .unwrap()
            .listings
            .insert(document_id.to_owned(), listing);
        Ok(())
    }

    async fn team_share(&self, _document_id: &str) -> Result<TeamShare, ArtifactError> {
        let world = self.0.lock().unwrap();
        Ok(TeamShare {
            team_id: world.team_id,
            level: world.team_level,
        })
    }

    async fn listed_in_team(
        &self,
        team_id: uuid::Uuid,
        _limit: u32,
    ) -> Result<Vec<GalleryEntry>, ArtifactError> {
        assert_eq!(team_id, team());
        Ok(self.0.lock().unwrap().entries.clone())
    }
}

impl GalleryShares for Fakes {
    async fn set_team_share(
        &self,
        _receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        level: Option<AccessLevel>,
    ) -> Result<(), ArtifactError> {
        let mut world = self.0.lock().unwrap();
        if world.fail_share {
            return Err(ArtifactError::Internal(anyhow::anyhow!("share failed")));
        }
        world.team_level = level;
        world.shares_set.push(level);
        Ok(())
    }

    async fn openable(
        &self,
        _user: &MacroUserIdStr<'static>,
        document_ids: &[String],
    ) -> Result<HashSet<String>, ArtifactError> {
        let world = self.0.lock().unwrap();
        Ok(document_ids
            .iter()
            .filter(|id| world.openable.contains(*id))
            .cloned()
            .collect())
    }
}

/// One artifact, `DOCUMENT`, owned by Ava.
impl ArtifactDocuments for Fakes {
    async fn create(
        &self,
        _principal: &model_owner::CreationPrincipal,
        _name: &str,
        _project_id: Option<uuid::Uuid>,
    ) -> Result<ArtifactDocument, ArtifactError> {
        unreachable!("the gallery creates nothing")
    }

    async fn discard(&self, _document_id: &str) {
        unreachable!("the gallery creates nothing")
    }

    async fn get(&self, document_id: &str) -> Result<Option<ArtifactDocument>, ArtifactError> {
        Ok((document_id == DOCUMENT).then(|| ArtifactDocument {
            document_id: DOCUMENT.to_owned(),
            name: "Pipeline".to_owned(),
            owner: Some(ava()),
            trashed: false,
        }))
    }

    async fn granted_level(
        &self,
        _document_id: &str,
        _user: &MacroUserIdStr<'static>,
    ) -> Result<Option<AccessLevel>, ArtifactError> {
        unreachable!("the gallery reads no grants")
    }

    async fn turn_off_link(&self, _document_id: &str) -> Result<(), ArtifactError> {
        unreachable!("the gallery leaves the link alone")
    }
}

fn service() -> (GalleryService<Fakes, Fakes>, Fakes) {
    let fakes = Fakes::default();
    fakes.0.lock().unwrap().team_id = Some(team());
    (GalleryService::new(fakes.clone(), fakes.clone()), fakes)
}

fn owner(user: MacroUserIdStr<'static>) -> EntityAccessReceipt<OwnerAccessLevel> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(user, DOCUMENT, EntityType::Document)
}

fn member(user: MacroUserIdStr<'static>) -> EntityAccessReceipt<MemberTeamRole> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        user,
        &team().to_string(),
        EntityType::Team,
    )
}

fn entry(document_id: &str) -> GalleryEntry {
    GalleryEntry {
        document_id: document_id.to_owned(),
        name: "Pipeline".to_owned(),
        owner_id: ava().as_ref().to_owned(),
        current_version: 3,
        updated_at: Utc.with_ymd_and_hms(2026, 12, 1, 9, 0, 0).unwrap(),
        remix_count: 2,
    }
}

#[tokio::test]
async fn listing_shares_with_the_team_at_view_and_unlisting_takes_it_back() {
    let (service, fakes) = service();

    assert!(service.set_listed(&owner(ava()), true).await.unwrap());
    {
        let world = fakes.0.lock().unwrap();
        assert_eq!(world.team_level, Some(AccessLevel::View));
        assert_eq!(
            world.listings[DOCUMENT],
            GalleryListing::Listed {
                team_id: team(),
                shared_by_listing: true,
            }
        );
    }
    assert!(service.listed(&owner(ava())).await.unwrap());

    assert!(!service.set_listed(&owner(ava()), false).await.unwrap());
    let world = fakes.0.lock().unwrap();
    assert_eq!(world.team_level, None);
    assert_eq!(world.listings[DOCUMENT], GalleryListing::default());
}

#[tokio::test]
async fn a_share_the_owner_set_stays_when_the_artifact_is_unlisted() {
    let (service, fakes) = service();
    fakes.0.lock().unwrap().team_level = Some(AccessLevel::View);

    service.set_listed(&owner(ava()), true).await.unwrap();
    service.set_listed(&owner(ava()), false).await.unwrap();

    let world = fakes.0.lock().unwrap();
    assert_eq!(world.team_level, Some(AccessLevel::View));
    assert!(world.shares_set.is_empty());
}

#[tokio::test]
async fn a_share_the_owner_raised_after_listing_stays_when_unlisted() {
    let (service, fakes) = service();
    service.set_listed(&owner(ava()), true).await.unwrap();
    fakes.0.lock().unwrap().team_level = Some(AccessLevel::Comment);

    service.set_listed(&owner(ava()), false).await.unwrap();

    let world = fakes.0.lock().unwrap();
    assert_eq!(world.team_level, Some(AccessLevel::Comment));
    assert!(!world.listings[DOCUMENT].is_listed());
}

#[tokio::test]
async fn listing_again_remembers_the_share_the_first_listing_made() {
    let (service, fakes) = service();
    service.set_listed(&owner(ava()), true).await.unwrap();
    service.set_listed(&owner(ava()), true).await.unwrap();

    service.set_listed(&owner(ava()), false).await.unwrap();

    assert_eq!(fakes.0.lock().unwrap().team_level, None);
}

#[tokio::test]
async fn only_the_recorded_owner_lists_an_artifact() {
    let (service, fakes) = service();

    let result = service.set_listed(&owner(ben()), true).await;

    assert!(matches!(result, Err(ArtifactError::NotGalleryOwner)));
    let world = fakes.0.lock().unwrap();
    assert!(world.listings.is_empty());
    assert!(world.shares_set.is_empty());
}

#[tokio::test]
async fn an_owner_on_no_team_has_no_gallery() {
    let (service, fakes) = service();
    fakes.0.lock().unwrap().team_id = None;

    let result = service.set_listed(&owner(ava()), true).await;

    assert!(matches!(result, Err(ArtifactError::NoTeam)));
    assert!(fakes.0.lock().unwrap().listings.is_empty());
}

#[tokio::test]
async fn a_failed_team_share_leaves_the_artifact_unlisted() {
    let (service, fakes) = service();
    fakes.0.lock().unwrap().fail_share = true;

    let result = service.set_listed(&owner(ava()), true).await;

    assert!(matches!(result, Err(ArtifactError::Internal(_))));
    assert_eq!(
        fakes.0.lock().unwrap().listings[DOCUMENT],
        GalleryListing::default()
    );
}

#[tokio::test]
async fn the_gallery_shows_only_what_the_person_can_open() {
    let (service, fakes) = service();
    {
        let mut world = fakes.0.lock().unwrap();
        world.entries = vec![entry(DOCUMENT), entry(OTHER)];
        world.openable.insert(DOCUMENT.to_owned());
    }

    let shown = service.gallery(&member(ben())).await.unwrap();

    assert_eq!(shown, vec![entry(DOCUMENT)]);
}
