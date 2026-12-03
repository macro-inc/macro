//! Asana response shapes, limited to the `opt_fields` each read requests.
//! Fixtures under `fixtures/` name the reference page for each shape.

use import_tracker::domain::model::ObjectId;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// A list response: `data` plus `next_page`, which every paginated response
/// carries and which is `null` on the last page
/// (https://developers.asana.com/docs/pagination). Items stay raw so one
/// unreadable item is skipped and counted instead of failing the page.
#[derive(Deserialize)]
pub(super) struct Page {
    pub data: Vec<Value>,
    /// Required: a response without it is malformed, not a last page.
    #[serde(deserialize_with = "Option::deserialize")]
    pub next_page: Option<NextPage>,
}

#[derive(Deserialize)]
pub(super) struct NextPage {
    pub offset: String,
}

/// A requested field: `Missing` when the response left it out, which is not
/// the same as an explicit empty value (`null`, `[]` or `0`).
#[derive(Default)]
pub(super) enum Field<T> {
    #[default]
    Missing,
    Present(T),
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Field<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        T::deserialize(deserializer).map(Field::Present)
    }
}

impl<T> Field<T> {
    pub fn is_missing(&self) -> bool {
        matches!(self, Field::Missing)
    }

    /// The value, when the response carried it.
    pub fn as_present(&self) -> Option<&T> {
        match self {
            Field::Missing => None,
            Field::Present(value) => Some(value),
        }
    }

    /// The value, or `T::default()` when the response left it out.
    pub fn or_default(self) -> T
    where
        T: Default,
    {
        match self {
            Field::Missing => T::default(),
            Field::Present(value) => value,
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Workspace {
    pub gid: ObjectId,
    pub name: String,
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
    /// Missing when the projection was not honoured; the reference stands.
    #[serde(default)]
    pub name: Field<String>,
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
    /// `Present(None)` is a task outside any section of that project.
    #[serde(default)]
    pub section: Field<Option<Named>>,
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
    pub completed: bool,
    #[serde(default)]
    pub notes: Field<Option<String>>,
    #[serde(default)]
    pub due_on: Field<Option<String>>,
    #[serde(default)]
    pub due_at: Field<Option<String>>,
    #[serde(default)]
    pub assignee: Field<Option<Ref>>,
    #[serde(default)]
    pub parent: Field<Option<Ref>>,
    #[serde(default)]
    pub memberships: Field<Vec<Membership>>,
    #[serde(default)]
    pub tags: Field<Vec<Tag>>,
    #[serde(default)]
    pub custom_fields: Field<Vec<CustomField>>,
    #[serde(default)]
    pub dependencies: Field<Vec<Ref>>,
    #[serde(default)]
    pub num_subtasks: Field<usize>,
    pub permalink_url: Option<String>,
    pub resource_subtype: Option<String>,
}

impl Task {
    /// Whether the response left out a field the mapping reads.
    pub fn degraded(&self) -> bool {
        self.notes.is_missing()
            || self.due_on.is_missing()
            || self.due_at.is_missing()
            || self.assignee.is_missing()
            || self.parent.is_missing()
            || self.memberships.is_missing()
            || self.tags.is_missing()
            || self.custom_fields.is_missing()
            || self.dependencies.is_missing()
            || self.num_subtasks.is_missing()
    }
}

/// What made a story. Only comments are imported.
#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum StorySubtype {
    CommentAdded,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
pub(super) struct Author {
    pub name: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct Story {
    pub gid: ObjectId,
    pub resource_subtype: StorySubtype,
    pub text: Option<String>,
    pub created_at: Option<String>,
    pub created_by: Option<Author>,
}
