//! A Home widget: which item it shows, and how.

use artifacts::domain::manifest::{MAX_PROPS, is_prop_name, is_scene_id};
use chrono::{DateTime, Utc};
use model_entity::EntityType;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::domain::error::HomeWidgetError;

/// The most widgets one person shows on Home. Each runs live, and every
/// artifact's origin loads the page runtime on its own.
pub const MAX_HOME_WIDGETS: usize = 6;

/// The most widgets one person keeps stored, shown or not: a widget whose
/// access ended stays stored and comes back with access, and every stored one
/// is within what the list reads, so it can be found to remove.
pub const MAX_STORED_HOME_WIDGETS: u8 = 32;

/// The tallest saved height of a widget, in pixels. Home fits a widget to a
/// lower cap; this only bounds what is stored.
pub const MAX_WIDGET_HEIGHT: u32 = 4096;

/// How many columns desktop Home's widget grid has; a widget spans 1 to this
/// many.
pub const HOME_GRID_COLUMNS: u8 = 4;

/// The fewest grid rows a sized widget spans: enough for its header and a
/// line of its item.
pub const MIN_WIDGET_ROWS: u8 = 2;

/// The most grid rows a sized widget spans.
pub const MAX_WIDGET_ROWS: u8 = 12;

/// The longest text property a widget passes an artifact's page, in
/// characters.
pub const MAX_WIDGET_PROP_CHARS: usize = 2000;

/// The kinds of item Home shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, strum::EnumString)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum WidgetItemKind {
    /// A document of any file type; an artifact is one.
    Document,
    /// A database.
    Database,
}

/// The item a widget shows.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WidgetItem {
    /// A document, by its id.
    Document(String),
    /// A database, by its id.
    Database(Uuid),
}

impl WidgetItem {
    /// The item an entity names, if Home shows its kind.
    pub fn from_entity(entity_type: EntityType, entity_id: &str) -> Result<Self, HomeWidgetError> {
        match entity_type {
            EntityType::Document => Ok(Self::Document(entity_id.to_owned())),
            EntityType::Database => Uuid::parse_str(entity_id)
                .map(Self::Database)
                .map_err(|_| HomeWidgetError::InvalidRequest("a database id is a UUID".to_owned())),
            _ => Err(HomeWidgetError::UnsupportedItem),
        }
    }

    /// Its kind.
    pub fn kind(&self) -> WidgetItemKind {
        match self {
            Self::Document(_) => WidgetItemKind::Document,
            Self::Database(_) => WidgetItemKind::Database,
        }
    }

    /// Its id, whichever kind it is: a person's widgets are keyed by it.
    pub fn id(&self) -> String {
        match self {
            Self::Document(id) => id.clone(),
            Self::Database(id) => id.to_string(),
        }
    }

    /// The entity access checks it as.
    pub fn entity_type(&self) -> EntityType {
        match self {
            Self::Document(_) => EntityType::Document,
            Self::Database(_) => EntityType::Database,
        }
    }
}

/// The cells a widget spans on desktop Home's grid, as the person resized it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WidgetSize {
    columns: u8,
    rows: u8,
}

impl WidgetSize {
    /// A size of 1 to [`HOME_GRID_COLUMNS`] columns and
    /// [`MIN_WIDGET_ROWS`] to [`MAX_WIDGET_ROWS`] rows.
    pub fn new(columns: u8, rows: u8) -> Result<Self, HomeWidgetError> {
        if !(1..=HOME_GRID_COLUMNS).contains(&columns) {
            return Err(HomeWidgetError::InvalidRequest(format!(
                "a widget spans 1 to {HOME_GRID_COLUMNS} columns"
            )));
        }
        if !(MIN_WIDGET_ROWS..=MAX_WIDGET_ROWS).contains(&rows) {
            return Err(HomeWidgetError::InvalidRequest(format!(
                "a widget spans {MIN_WIDGET_ROWS} to {MAX_WIDGET_ROWS} rows"
            )));
        }
        Ok(Self { columns, rows })
    }

    /// The columns it spans.
    pub fn columns(&self) -> u8 {
        self.columns
    }

    /// The rows it spans.
    pub fn rows(&self) -> u8 {
        self.rows
    }
}

/// How a widget shows its item. An artifact's scene and props are the
/// settings a document embed keeps (`block-artifact/core/embed-settings.ts`),
/// checked for shape here; the app passes the page only those its version
/// declares, of their declared type, and other items ignore them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WidgetSettings {
    scene: Option<String>,
    props: Map<String, Value>,
    height: Option<u32>,
    size: Option<WidgetSize>,
}

impl WidgetSettings {
    /// Settings from what the person chose: a scene id (`None` is the main
    /// page), props of name to string, number or boolean, and the widget's
    /// last measured height in pixels.
    pub fn new(
        scene: Option<String>,
        props: Map<String, Value>,
        height: Option<u32>,
    ) -> Result<Self, HomeWidgetError> {
        if let Some(scene) = &scene
            && !is_scene_id(scene)
        {
            return Err(HomeWidgetError::InvalidRequest(format!(
                "scene {scene:?} is not a scene id"
            )));
        }

        if props.len() > MAX_PROPS {
            return Err(HomeWidgetError::InvalidRequest(format!(
                "a widget sets at most {MAX_PROPS} properties"
            )));
        }
        for (name, value) in &props {
            if !is_prop_name(name) {
                return Err(HomeWidgetError::InvalidRequest(format!(
                    "property name {name:?} must be 1 to 64 letters, digits or `_`"
                )));
            }
            let value_ok = match value {
                Value::String(text) => text.chars().count() <= MAX_WIDGET_PROP_CHARS,
                Value::Number(_) | Value::Bool(_) => true,
                Value::Null | Value::Array(_) | Value::Object(_) => false,
            };
            if !value_ok {
                return Err(HomeWidgetError::InvalidRequest(format!(
                    "property {name:?} must be a number, a boolean or text of at most {MAX_WIDGET_PROP_CHARS} characters"
                )));
            }
        }

        if let Some(height) = height
            && !(1..=MAX_WIDGET_HEIGHT).contains(&height)
        {
            return Err(HomeWidgetError::InvalidRequest(format!(
                "a widget's height is 1 to {MAX_WIDGET_HEIGHT} pixels"
            )));
        }

        Ok(Self {
            scene,
            props,
            height,
            size: None,
        })
    }

    /// These settings with the grid cells the widget spans; `None` fits it
    /// across the grid at its content's height.
    #[must_use]
    pub fn with_size(self, size: Option<WidgetSize>) -> Self {
        Self { size, ..self }
    }

    /// The artifact scene it shows; `None` is the main page.
    pub fn scene(&self) -> Option<&str> {
        self.scene.as_deref()
    }

    /// The props it passes an artifact's page, by name.
    pub fn props(&self) -> &Map<String, Value> {
        &self.props
    }

    /// The widget's last measured height in pixels, if measured.
    pub fn height(&self) -> Option<u32> {
        self.height
    }

    /// The grid cells it spans, if the person resized it.
    pub fn size(&self) -> Option<WidgetSize> {
        self.size
    }
}

/// An item on a person's Home.
#[derive(Debug, Clone, PartialEq)]
pub struct HomeWidget {
    /// The item.
    pub item: WidgetItem,
    /// Its name.
    pub name: String,
    /// Its owner.
    pub owner_id: String,
    /// A document's file type (`md`, `pdf`, `canvas`, `artifact`, ...);
    /// `None` for a database and for a document stored without one.
    pub file_type: Option<String>,
    /// How it shows.
    pub settings: WidgetSettings,
    /// When it was added.
    pub added_at: DateTime<Utc>,
}
