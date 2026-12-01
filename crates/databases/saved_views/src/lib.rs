//! Facade over the split `saved_views` crates, kept so imports such as
//! `saved_views::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `saved_views_core`: the domain: models, ports and services. No I/O.
//! - `saved_views_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`saved_views_core`).
pub use saved_views_core as domain;

pub use saved_views_outbound::merge;

use saved_views_outbound::pgsql;

use saved_views_core::storage;

use chrono::{DateTime, Utc};

use macro_uuid::generate_uuid_v7;

use serde::{Deserialize, Serialize};

use utoipa::ToSchema;

use uuid::Uuid;

pub use pgsql::PgViewStorage;

pub use storage::{ExcludedDefaultViewStorage, ViewPatch};

#[derive(Clone, Serialize, Deserialize, Debug, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub id: Uuid,
    pub user_id: String,
    pub name: String,
    /// It is an explicit choice that the structure of the view configuration
    /// is up to the frontend. The structure and composition of view configuration
    /// is still very much in flux.
    pub config: serde_json::Value,
    /// Validated icon and color metadata, independent of configuration revisions.
    #[serde(default)]
    pub appearance: Option<entity_kind::EntityAppearance>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Optimistic-write revision, omitted from legacy REST responses.
    #[serde(skip)]
    #[schema(ignore)]
    pub revision: i64,
    /// Requested share; effective visibility is determined by the service.
    #[serde(skip)]
    #[schema(ignore)]
    pub shared_team_id: Option<Uuid>,
}

impl View {
    pub fn new(user_id: String, name: String, config: serde_json::Value) -> Self {
        let now = Utc::now();
        Self {
            id: generate_uuid_v7(),
            user_id,
            name,
            config,
            appearance: None,
            created_at: now,
            updated_at: now,
            revision: 1,
            shared_team_id: None,
        }
    }
}

/// Frontend can define any set of its own default views for the user.
/// This is a list of views that are excluded from the default views list on the frontend.
///
/// It is important that the frontend can quickly iterate on default views, for that reason
/// we don't keep track of default views in the database, only those that are explicitly excluded.
#[derive(Clone, Serialize, Deserialize, Debug, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExcludedDefaultView {
    id: Uuid,
    pub user_id: String,
    pub default_view_id: String,
}

impl ExcludedDefaultView {
    pub fn new(user_id: String, default_view_id: String) -> Self {
        Self {
            id: generate_uuid_v7(),
            user_id,
            default_view_id,
        }
    }
}
