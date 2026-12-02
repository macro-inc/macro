//! The team gallery over its ports.

#[cfg(test)]
mod test;

use entity_access::domain::models::{EntityAccessReceipt, MemberTeamRole};
use models_permissions::share_permission::access_level::{AccessLevel, OwnerAccessLevel};

use crate::domain::error::ArtifactError;
use crate::domain::gallery::api::GalleryApi;
use crate::domain::gallery::models::{GalleryEntry, GalleryListing};
use crate::domain::gallery::ports::{GalleryListings, GalleryShares};
use crate::domain::ports::{ArtifactDocument, ArtifactDocuments};

/// The most artifacts a gallery lists.
const GALLERY_LIMIT: u32 = 200;

/// The team gallery.
pub struct GalleryService<Listings, Documents> {
    listings: Listings,
    documents: Documents,
}

impl<Listings, Documents> GalleryService<Listings, Documents>
where
    Listings: GalleryListings,
    Documents: ArtifactDocuments + GalleryShares,
{
    /// The gallery over listings in `listings` and documents through
    /// `documents`.
    pub fn new(listings: Listings, documents: Documents) -> Self {
        Self {
            listings,
            documents,
        }
    }

    async fn document(&self, document_id: &str) -> Result<ArtifactDocument, ArtifactError> {
        self.documents
            .get(document_id)
            .await?
            .ok_or(ArtifactError::NotFound)
    }

    /// List `document`. A team with no share of it gets View, and the
    /// listing records that it made that share, before making it: a share
    /// that then fails leaves it unlisted, so no share goes unrecorded.
    async fn list(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        document: &ArtifactDocument,
    ) -> Result<(), ArtifactError> {
        let share = self.listings.team_share(&document.document_id).await?;
        let team_id = share.team_id.ok_or(ArtifactError::NoTeam)?;

        let shared_by_listing = share.level.is_none();
        tracing::Span::current().record("shared_by_listing", shared_by_listing);
        self.listings
            .set_listing(
                &document.document_id,
                GalleryListing::Listed {
                    team_id,
                    shared_by_listing,
                },
            )
            .await?;
        if !shared_by_listing {
            return Ok(());
        }

        let shared = self
            .documents
            .set_team_share(receipt, Some(AccessLevel::View))
            .await;
        if let Err(error) = shared {
            self.listings
                .set_listing(&document.document_id, GalleryListing::Unlisted)
                .await
                .inspect_err(|unlist| {
                    tracing::error!(error = ?unlist, "failed to unlist after its team share failed");
                })?;
            return Err(error);
        }
        Ok(())
    }

    /// Unlist `document`, removing the team share its listing made while it
    /// is still View. A share the owner raised since is theirs and stays.
    async fn unlist(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        document: &ArtifactDocument,
        listing: GalleryListing,
    ) -> Result<(), ArtifactError> {
        if let GalleryListing::Listed {
            shared_by_listing: true,
            ..
        } = listing
        {
            let share = self.listings.team_share(&document.document_id).await?;
            let removes = share.level == Some(AccessLevel::View);
            tracing::Span::current().record("removed_team_share", removes);
            if removes {
                self.documents.set_team_share(receipt, None).await?;
            }
        }
        self.listings
            .set_listing(&document.document_id, GalleryListing::Unlisted)
            .await
    }
}

impl<Listings, Documents> GalleryApi for GalleryService<Listings, Documents>
where
    Listings: GalleryListings,
    Documents: ArtifactDocuments + GalleryShares,
{
    #[tracing::instrument(name = "artifact.gallery.listing", skip_all, fields(document_id = %receipt.entity().entity_id), err)]
    async fn listed(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
    ) -> Result<bool, ArtifactError> {
        let document = self.document(&receipt.entity().entity_id).await?;
        Ok(self
            .listings
            .listing(&document.document_id)
            .await?
            .is_listed())
    }

    #[tracing::instrument(
        name = "artifact.gallery.set_listed",
        skip_all,
        fields(
            document_id = %receipt.entity().entity_id,
            listed,
            shared_by_listing = tracing::field::Empty,
            removed_team_share = tracing::field::Empty,
        ),
        err
    )]
    async fn set_listed(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        listed: bool,
    ) -> Result<bool, ArtifactError> {
        let document = self.document(&receipt.entity().entity_id).await?;
        // Listing shares the artifact with a whole team, which only its
        // recorded owner decides: an Owner grant can come from a share or a
        // folder.
        let recorded_owner = match (&document.owner, receipt.acting_user_id()) {
            (Some(owner), Some(caller)) => owner.as_ref() == caller.as_ref(),
            _ => false,
        };
        if !recorded_owner {
            return Err(ArtifactError::NotGalleryOwner);
        }
        if document.trashed {
            return Err(ArtifactError::NotFound);
        }

        let listing = self.listings.listing(&document.document_id).await?;
        match (listing.is_listed(), listed) {
            (false, true) => self.list(receipt, &document).await?,
            (true, false) => self.unlist(receipt, &document, listing).await?,
            // Already as asked: listing again must not forget a share the
            // first listing made.
            (true, true) | (false, false) => {}
        }
        Ok(listed)
    }

    #[tracing::instrument(
        name = "artifact.gallery.list",
        skip_all,
        fields(team_id = %receipt.entity().entity_id, listed = tracing::field::Empty, shown = tracing::field::Empty),
        err
    )]
    async fn gallery(
        &self,
        receipt: &EntityAccessReceipt<MemberTeamRole>,
    ) -> Result<Vec<GalleryEntry>, ArtifactError> {
        let user = receipt
            .acting_user_id()
            .ok_or(ArtifactError::NoActingUser)?;
        let team_id = uuid::Uuid::parse_str(&receipt.entity().entity_id).map_err(|error| {
            ArtifactError::Internal(anyhow::anyhow!("team receipt id: {error}"))
        })?;

        let listed = self.listings.listed_in_team(team_id, GALLERY_LIMIT).await?;
        let span = tracing::Span::current();
        span.record("listed", listed.len());
        if listed.is_empty() {
            span.record("shown", 0);
            return Ok(listed);
        }

        // Listing shares an artifact with its team, but the owner can take
        // that share back in the share dialog; the gallery shows only what
        // the person can still open.
        let ids = listed
            .iter()
            .map(|entry| entry.document_id.clone())
            .collect::<Vec<_>>();
        let openable = self.documents.openable(user, &ids).await?;
        let shown = listed
            .into_iter()
            .filter(|entry| openable.contains(&entry.document_id))
            .collect::<Vec<_>>();
        span.record("shown", shown.len());
        Ok(shown)
    }
}
