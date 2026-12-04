//! Public links: the visitor's view, reports of a public page, and the team
//! policy that allows them.
//!
//! Everyone who arrives by a public link gets the visitor's view, signed in
//! or not: the current version, with a content token that names nobody, so
//! nothing the page loads runs as anyone. The link serves only while it is
//! public, the artifact is out of the trash, and the owner's team allows
//! public links; turning any of those off stops new tokens, and a token
//! already issued lapses within its lifetime.

use entity_access::domain::models::{Entity, EntityPermission};
use models_permissions::share_permission::access_level::AccessLevel;

use super::*;
use crate::domain::models::{NewReport, PublicLinkFacts};
use crate::domain::runtime_service::page_level;

/// The longest report a visitor can send.
const MAX_REASON_CHARS: usize = 2000;

/// The team a team receipt is for.
pub(super) fn team_of(entity: &Entity) -> Result<uuid::Uuid, ArtifactError> {
    uuid::Uuid::parse_str(&entity.entity_id)
        .map_err(|error| ArtifactError::Internal(anyhow::anyhow!("team receipt id: {error}")))
}

impl<Versions, Objects, Documents, Rollout, Records, Databases, Saved>
    ArtifactService<Versions, Objects, Documents, Rollout, Records, Databases, Saved>
where
    Versions: ArtifactVersions,
    Objects: ArtifactObjects,
    Documents: ArtifactDocuments,
    Rollout: ArtifactsRollout,
    Records: ArtifactRecords + ArtifactPolicies + ArtifactReports,
    Databases: ArtifactDatabases,
    Saved: VersionSaved,
{
    /// The artifact `document_id` while its public link serves. Anything
    /// else is not found, so a visitor learns nothing about a page that is
    /// not public.
    pub(super) async fn serving_document(
        &self,
        document_id: &str,
    ) -> Result<ArtifactDocument, ArtifactError> {
        let document = self.document(document_id).await?;
        let serves = !document.trashed
            && self
                .records
                .public_link(document_id)
                .await?
                .is_some_and(PublicLinkFacts::serves);
        if serves {
            Ok(document)
        } else {
            Err(ArtifactError::NotFound)
        }
    }

    /// Whether the receipt's caller gets their own view or the visitor's.
    ///
    /// A link grants View at most, so anyone with more holds a grant of their
    /// own. At View, the decision matters only while the link is public: the
    /// caller then gets their own view if they are in the owner's team or hold
    /// a grant of their own, and the visitor's view otherwise. Signed out is
    /// always a visitor.
    pub(super) async fn audience_of(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Audience, ArtifactError> {
        let Some(user) = receipt.acting_user_id() else {
            return Ok(Audience::Visitor);
        };
        let EntityPermission::AccessLevel {
            access_level: opened,
        } = receipt.entity_permission()
        else {
            return Ok(Audience::Visitor);
        };
        // A link grants View at most, so anything more is a grant of its own.
        if *opened > AccessLevel::View {
            return Ok(Audience::Viewer);
        }

        // Only a public link lets in people outside the owner's
        // organization; the runtime's credential applies the same rule.
        let document_id = &receipt.entity().entity_id;
        let link_is_public = self
            .records
            .public_link(document_id)
            .await?
            .is_some_and(|facts| facts.link_is_public);
        if !link_is_public {
            return Ok(Audience::Viewer);
        }
        let granted = self.documents.granted_level(document_id, user).await?;
        let in_organization =
            granted.is_none() && self.records.in_owner_team(document_id, user).await?;
        match page_level(*opened, granted, in_organization) {
            Ok(_) => Ok(Audience::Viewer),
            Err(ArtifactError::LinkOnly) => Ok(Audience::Visitor),
            Err(error) => Err(error),
        }
    }

    /// Refuses a caller who gets the visitor's view. The routes that return
    /// an artifact, its versions or their files to a signed-in caller answer
    /// only people with their own view: a visitor reaches the current
    /// version through the public page alone, which also checks that the
    /// link still serves (the team's switch, trash).
    pub(super) async fn refuse_visitor(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<(), ArtifactError> {
        match self.audience_of(receipt).await? {
            Audience::Viewer => Ok(()),
            Audience::Visitor => Err(ArtifactError::LinkOnly),
        }
    }

    /// The current version of `document`, opened at `scene`, for a visitor.
    /// Old versions can hold what the owner has since removed, so a visitor
    /// never gets one.
    pub(super) async fn visitor_view_of(
        &self,
        document: ArtifactDocument,
        scene: Option<String>,
        now: DateTime<Utc>,
    ) -> Result<VisitorView, ArtifactError> {
        let version = self.current(&document.document_id).await?;
        tracing::Span::current().record("version", version.number);
        let view = self.view_of(&version, scene, &Viewer::Visitor, now)?;
        Ok(VisitorView {
            name: document.name,
            view,
        })
    }

    /// File a visitor's report of a page that serves, against the version it
    /// serves now.
    pub(super) async fn report_page(
        &self,
        document_id: &str,
        reason: String,
    ) -> Result<(), ArtifactError> {
        let reason = reason.trim().to_owned();
        let chars = reason.chars().count();
        if chars == 0 || chars > MAX_REASON_CHARS {
            return Err(ArtifactError::InvalidRequest(format!(
                "say what is wrong with the page in 1 to {MAX_REASON_CHARS} characters"
            )));
        }

        let document = self.serving_document(document_id).await?;
        let version = self
            .versions
            .current_number(&document.document_id)
            .await?
            .ok_or(ArtifactError::NotFound)?;
        tracing::Span::current().record("version", version);
        self.records
            .insert_report(&NewReport {
                id: uuid::Uuid::now_v7(),
                document_id: document.document_id,
                version,
                reason,
            })
            .await
    }

    /// A team admin's decision on an artifact's open reports. The artifact
    /// must be owned in the admin's team; one that is not is not found.
    pub(super) async fn review(
        &self,
        receipt: &EntityAccessReceipt<AdminTeamRole>,
        document_id: &str,
        decision: ReportDecision,
    ) -> Result<(), ArtifactError> {
        let team_id = team_of(receipt.entity())?;
        if !self.records.owned_in_team(document_id, team_id).await? {
            return Err(ArtifactError::NotFound);
        }
        let reviewer = receipt
            .acting_user_id()
            .ok_or(ArtifactError::NoActingUser)?;

        if decision == ReportDecision::TakeDown {
            self.documents.turn_off_link(document_id).await?;
        }
        let closed = self
            .records
            .resolve_reports(document_id, reviewer.as_ref())
            .await?;
        tracing::Span::current().record("closed", closed);
        Ok(())
    }
}
