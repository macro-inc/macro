//! Asana response shapes, limited to the `opt_fields` each read requests.
//! Fixtures under `fixtures/` name the reference page for each shape.

use import_tracker::domain::model::ObjectId;
use serde::Deserialize;
use serde_json::Value;

/// A list response: `data` plus `next_page`, which is `null` on the last page
/// (https://developers.asana.com/docs/pagination). Items stay raw so one
/// unreadable item is skipped with a warning instead of failing the page.
#[derive(Deserialize)]
pub(super) struct Page {
    pub data: Vec<Value>,
    pub next_page: Option<NextPage>,
}

#[derive(Deserialize)]
pub(super) struct NextPage {
    pub offset: String,
}

#[derive(Deserialize)]
pub(super) struct Workspace {
    pub gid: ObjectId,
}

#[derive(Deserialize)]
pub(super) struct WireUser {
    pub gid: ObjectId,
    pub name: String,
    pub email: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct Ref {
    pub gid: ObjectId,
}

#[derive(Deserialize)]
pub(super) struct Named {
    pub gid: ObjectId,
    pub name: String,
}

#[derive(Deserialize)]
pub(super) struct Project {
    pub gid: ObjectId,
    pub name: String,
    #[serde(default)]
    pub notes: Option<String>,
    pub permalink_url: Option<String>,
    pub team: Option<Named>,
}

#[derive(Deserialize)]
pub(super) struct Membership {
    pub project: Option<Ref>,
    pub section: Option<Named>,
}

#[derive(Deserialize)]
pub(super) struct Tag {
    pub name: String,
}

#[derive(Deserialize)]
pub(super) struct CustomField {
    pub display_value: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct Task {
    pub gid: ObjectId,
    pub name: String,
    #[serde(default)]
    pub notes: Option<String>,
    pub completed: bool,
    pub due_on: Option<String>,
    pub assignee: Option<Ref>,
    pub parent: Option<Ref>,
    #[serde(default)]
    pub memberships: Vec<Membership>,
    #[serde(default)]
    pub tags: Vec<Tag>,
    #[serde(default)]
    pub custom_fields: Vec<CustomField>,
    #[serde(default)]
    pub dependencies: Vec<Ref>,
    #[serde(default)]
    pub num_subtasks: usize,
    pub permalink_url: Option<String>,
    pub resource_subtype: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct Author {
    pub name: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct Story {
    pub gid: ObjectId,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub text: Option<String>,
    pub created_at: Option<String>,
    pub created_by: Option<Author>,
}
