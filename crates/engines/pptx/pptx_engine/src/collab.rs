//! Collaborative editing: a presentation as flat CRDT maps.
//!
//! Peers share a presentation as string maps (Loro containers in the web app
//! and on the sync service). Each entry is a unit that two people rarely edit
//! at once, so concurrent edits to different entries merge, and edits to the
//! same entry resolve last-writer-wins:
//!
//! | container | key | value |
//! | --- | --- | --- |
//! | `pptxMeta` | `format` | format version |
//! | `pptxParts` | part name | XML text, or `b64:` + base64; a slide or the presentation part without its shapes or slide list |
//! | `pptxTypes` | `default\|ext`, `override\|part` | content type |
//! | `pptxRels` | `relsPart\|rId` | `<Relationship/>` element |
//! | `pptxSlides`, `pptxSlideOrder` | slide id | rId, position key |
//! | `pptxShapes`, `pptxShapeOrder` | `slidePart\|shape id` | shape XML, position key |
//! | `pptxText` (format 2+) | `slidePart\|shape id\|sp id` | a text body as rich text ([`TextEntry`]) |
//! | `opcAssets` (format 3) | part name | an offloaded binary part's `AssetDescriptor` JSON |
//!
//! Format 1 ([`Layout::Shapes`]) keeps each shape whole, text included, so
//! two people typing in one text box overwrite each other. Format 2
//! ([`Layout::Text`]) moves the text bodies of slide shapes into rich texts
//! that merge character by character (see [`text_body`]); the shape entry
//! keeps a placeholder where each body was. Format 3 ([`Layout::Assets`])
//! is format 2 with binary parts (media, fonts, embeddings) moved out of
//! `pptxParts` into private storage: `opcAssets` names each one by its
//! descriptor, and peers fetch the bytes themselves ([`assets`]). This engine
//! reads all three and writes format 1 unless asked for a newer layout
//! ([`Presentation::enable_collab_with`], [`Presentation::upgrade_collab_layout`]).
//!
//! In format 3 a new or changed binary part leaves [`Presentation::collab_changes`]
//! as a pending asset: an `opcAssets` entry whose value is
//! [`assets::PENDING_ASSET_PREFIX`] and the bytes in base64. The writer stores
//! the bytes and writes their descriptor instead; a pending value never
//! reaches the shared document.
//!
//! A collaborative [`Presentation`] keeps a mirror of the maps. After local
//! edits, [`Presentation::collab_changes`] reports the entries to write; remote
//! changes come in through [`Presentation::apply_collab_changes`]. New parts,
//! relationships, slides and shapes get random names and ids so concurrent
//! additions never collide (see [`crate::opc::IdSource`]).

mod assemble;
pub mod assets;
mod decompose;
#[cfg(feature = "loro")]
pub mod loro;
pub mod order;
pub mod text_body;
mod text_layout;

use crate::edit::EditResult;
use crate::error::{Error, Result};
use crate::model::presentation::Presentation;
use crate::opc::{CONTENT_TYPES_PART, ContentTypes, IdSource};
use decompose::scoped;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use text_body::{DeltaOp, TextBody};

/// The newest entry layout this engine reads, stored in `pptxMeta.format`.
pub const FORMAT_VERSION: u32 = 3;

/// How the shared maps hold a presentation.
///
/// Ordered oldest first: a presentation never moves back to an older layout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layout {
    /// Format 1: every shape whole, its text included.
    #[default]
    Shapes,
    /// Format 2: the text bodies of slide shapes as rich texts in
    /// `pptxText`.
    Text,
    /// Format 3: format 2 with binary parts offloaded to `opcAssets`.
    Assets,
}

impl Layout {
    /// The `pptxMeta.format` value.
    pub fn format(self) -> u32 {
        match self {
            Layout::Shapes => 1,
            Layout::Text => 2,
            Layout::Assets => 3,
        }
    }

    /// The layout a `pptxMeta.format` value names, if this engine knows it.
    pub fn from_format(format: u32) -> Option<Self> {
        match format {
            1 => Some(Layout::Shapes),
            2 => Some(Layout::Text),
            3 => Some(Layout::Assets),
            _ => None,
        }
    }
}

/// Separates a part name from the item it scopes in composite keys.
pub const KEY_SEPARATOR: char = '|';

/// Names of the maps that hold a collaborative presentation.
pub mod container {
    /// Format metadata.
    pub const META: &str = "pptxMeta";
    /// Parts by name (slides and the presentation part as frames).
    pub const PARTS: &str = "pptxParts";
    /// Content types (`default|ext`, `override|part`).
    pub const TYPES: &str = "pptxTypes";
    /// Relationships (`relsPart|rId`).
    pub const RELS: &str = "pptxRels";
    /// Slide id → relationship id from the presentation part.
    pub const SLIDES: &str = "pptxSlides";
    /// Slide id → position key.
    pub const SLIDE_ORDER: &str = "pptxSlideOrder";
    /// `slidePart|shape key` → shape XML.
    pub const SHAPES: &str = "pptxShapes";
    /// `slidePart|shape key` → position key (z-order).
    pub const SHAPE_ORDER: &str = "pptxShapeOrder";
    /// `slidePart|shape key|sp id` → text body (format 2). Not a string map:
    /// each value is a map with the body's raw XML and a rich text.
    pub const TEXT: &str = "pptxText";
    /// Part name → offloaded binary part's `AssetDescriptor` JSON (format 3;
    /// `office_assets_core::OPC_ASSETS_CONTAINER`).
    pub const OPC_ASSETS: &str = "opcAssets";
    /// Every string map.
    pub const ALL: [&str; 9] = [
        META,
        PARTS,
        TYPES,
        RELS,
        SLIDES,
        SLIDE_ORDER,
        SHAPES,
        SHAPE_ORDER,
        OPC_ASSETS,
    ];
}

/// One entry written (`value`) or deleted (`None`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct EntryChange {
    /// The map.
    pub container: String,
    /// The key within it.
    pub key: String,
    /// The new value; absent or null deletes the entry.
    #[serde(default)]
    pub value: Option<String>,
}

/// One text body shared as rich text (format 2).
///
/// In the shared document it is a map: `raw` and `hash` are written once
/// (when the body is first shared) and never edited, `tag` and `head` are
/// plain values, and `text` is a rich text whose marks are the attributes
/// of [`text_body`]. On the wire `text` is that rich text's content as a
/// delta of inserts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "TextEntryWire", try_from = "TextEntryWire")]
pub struct TextEntry {
    /// The body's XML as first shared.
    pub raw: String,
    /// The hash of the content `raw` holds ([`TextBody::hash`]): while the
    /// content still hashes to it, the body is written as `raw` exactly.
    pub hash: String,
    /// The content.
    pub body: TextBody,
}

#[derive(Serialize, Deserialize)]
#[cfg_attr(
    feature = "typescript",
    derive(specta::Type),
    serde(rename = "TextEntry")
)]
struct TextEntryWire {
    raw: String,
    hash: String,
    tag: String,
    head: String,
    text: Vec<DeltaOp>,
}

/// On the wire a `TextEntry` is its `TextEntryWire`.
#[cfg(feature = "typescript")]
impl specta::Type for TextEntry {
    fn definition(types: &mut specta::Types) -> specta::datatype::DataType {
        TextEntryWire::definition(types)
    }
}

impl From<TextEntry> for TextEntryWire {
    fn from(entry: TextEntry) -> Self {
        Self {
            text: entry.body.to_delta(),
            raw: entry.raw,
            hash: entry.hash,
            tag: entry.body.tag,
            head: entry.body.head,
        }
    }
}

impl TryFrom<TextEntryWire> for TextEntry {
    type Error = String;

    fn try_from(wire: TextEntryWire) -> std::result::Result<Self, String> {
        if wire
            .text
            .iter()
            .any(|op| !matches!(op, DeltaOp::Insert { .. }))
        {
            return Err("a shared text's content is a delta of inserts".into());
        }
        let mut body = TextBody {
            tag: wire.tag,
            head: wire.head,
            chars: Vec::new(),
        };
        body.apply(&wire.text);
        Ok(Self {
            raw: wire.raw,
            hash: wire.hash,
            body,
        })
    }
}

/// A change to one shared text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum TextEdit {
    /// The text is new, or replaced whole (what a peer sends for a text
    /// another peer changed: its current state).
    Set {
        /// The whole entry.
        entry: TextEntry,
    },
    /// Edits to the text: the head when it changed, and a rich-text delta
    /// whose counts are UTF-16 code units (as Loro's JavaScript text
    /// counts).
    Update {
        /// The new head.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        head: Option<String>,
        /// The text delta.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        delta: Vec<DeltaOp>,
    },
    /// The text is gone.
    Delete,
}

/// One change to the `pptxText` container.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct TextChange {
    /// The text's key.
    pub text: String,
    /// What changed.
    #[serde(flatten)]
    pub edit: TextEdit,
}

/// One change to the shared maps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(untagged)]
pub enum CollabChange {
    /// A string-map entry.
    Entry(EntryChange),
    /// A shared text.
    Text(TextChange),
}

impl CollabChange {
    /// The string-map change, when it is one.
    pub fn entry(&self) -> Option<&EntryChange> {
        match self {
            CollabChange::Entry(c) => Some(c),
            CollabChange::Text(_) => None,
        }
    }
}

impl From<EntryChange> for CollabChange {
    fn from(change: EntryChange) -> Self {
        CollabChange::Entry(change)
    }
}

impl From<TextChange> for CollabChange {
    fn from(change: TextChange) -> Self {
        CollabChange::Text(change)
    }
}

/// The flattened wire object's index signature covers the named text map too.
#[cfg(feature = "typescript")]
#[derive(Serialize, specta::Type)]
#[serde(untagged)]
#[expect(dead_code, reason = "used only to describe the TypeScript wire type")]
enum EntryMap {
    Strings(BTreeMap<String, String>),
    Texts(BTreeMap<String, TextEntry>),
}

/// A collaborative presentation's maps: container → key → value, and the
/// shared texts (format 2).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "typescript",
    derive(specta::Type),
    serde(rename = "CollabEntries")
)]
pub struct Entries {
    /// The string maps.
    #[serde(flatten)]
    #[cfg_attr(feature = "typescript", specta(type = BTreeMap<String, EntryMap>))]
    pub maps: BTreeMap<String, BTreeMap<String, String>>,
    /// The shared texts by key.
    #[serde(
        rename = "pptxText",
        default,
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub texts: BTreeMap<String, TextEntry>,
}

static EMPTY: BTreeMap<String, String> = BTreeMap::new();

impl Entries {
    /// The entries a list of changes leaves when applied to nothing.
    pub fn from_changes(changes: &[CollabChange]) -> Result<Self> {
        let mut entries = Self::default();
        entries.apply(changes)?;
        Ok(entries)
    }

    /// One map (empty when absent).
    pub fn map(&self, container: &str) -> &BTreeMap<String, String> {
        self.maps.get(container).unwrap_or(&EMPTY)
    }

    /// One value.
    pub fn get(&self, container: &str, key: &str) -> Option<&str> {
        self.maps.get(container)?.get(key).map(String::as_str)
    }

    /// One shared text.
    pub fn text(&self, key: &str) -> Option<&TextEntry> {
        self.texts.get(key)
    }

    /// Keys of the shared texts that start with `prefix`.
    fn text_keys<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.texts
            .range::<str, _>((
                std::ops::Bound::Included(prefix),
                std::ops::Bound::Unbounded,
            ))
            .take_while(move |(k, _)| k.starts_with(prefix))
            .map(|(k, _)| k.as_str())
    }

    /// Keys of one map.
    pub fn keys(&self, container: &str) -> impl Iterator<Item = &str> {
        self.map(container).keys().map(String::as_str)
    }

    /// Entries of one map whose key starts with `prefix`.
    pub fn prefixed<'a>(
        &'a self,
        container: &str,
        prefix: &'a str,
    ) -> impl Iterator<Item = (&'a str, &'a str)> + 'a {
        self.map(container)
            .range::<str, _>((
                std::ops::Bound::Included(prefix),
                std::ops::Bound::Unbounded,
            ))
            .take_while(move |(k, _)| k.starts_with(prefix))
            .map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// Writes or deletes one entry.
    pub fn set(&mut self, container: &str, key: &str, value: Option<String>) {
        match value {
            Some(value) => {
                self.maps
                    .entry(container.to_owned())
                    .or_default()
                    .insert(key.to_owned(), value);
            }
            None => {
                if let Some(map) = self.maps.get_mut(container) {
                    map.remove(key);
                }
            }
        }
    }

    /// Applies changes in order. A text update that doesn't fit the text
    /// it edits (a count past its end) is an error, and leaves the entries
    /// partly changed; an update to a text that is gone is ignored.
    pub fn apply(&mut self, changes: &[CollabChange]) -> Result<()> {
        for change in changes {
            match change {
                CollabChange::Entry(c) => self.set(&c.container, &c.key, c.value.clone()),
                CollabChange::Text(c) => self.apply_text(c)?,
            }
        }
        Ok(())
    }

    fn apply_text(&mut self, change: &TextChange) -> Result<()> {
        match &change.edit {
            TextEdit::Set { entry } => {
                self.texts.insert(change.text.clone(), entry.clone());
            }
            TextEdit::Delete => {
                self.texts.remove(&change.text);
            }
            TextEdit::Update { head, delta } => {
                // A text another peer removed (with its shape) takes no edits.
                let Some(entry) = self.texts.get_mut(&change.text) else {
                    return Ok(());
                };
                let delta = text_body::from_utf16(&entry.body.chars, delta).ok_or_else(|| {
                    Error::InvalidEdit(format!(
                        "the update doesn't fit shared text {}",
                        change.text
                    ))
                })?;
                entry.body.apply(&delta);
                if let Some(head) = head {
                    entry.body.head = head.clone();
                }
            }
        }
        Ok(())
    }

    /// Refuses a layout newer than [`FORMAT_VERSION`]: an older engine would
    /// misread it and its writes would corrupt it. An unreadable version
    /// counts as newer.
    pub fn check_format(&self) -> Result<()> {
        let Some(value) = self.get(container::META, "format") else {
            return Ok(());
        };
        match value.trim().parse::<u32>() {
            Ok(found) if found <= FORMAT_VERSION => Ok(()),
            Ok(found) => Err(Error::NewerFormat {
                found,
                known: FORMAT_VERSION,
            }),
            Err(_) => Err(Error::NewerFormat {
                found: u32::MAX,
                known: FORMAT_VERSION,
            }),
        }
    }

    /// The content type the entries give part `name`: its override, else
    /// the default for its extension.
    pub fn content_type_of(&self, name: &str) -> Option<&str> {
        if let Some(ct) = self.get(container::TYPES, &decompose::scoped("override", name)) {
            return Some(ct);
        }
        let ext = assets::extension(name)?.to_ascii_lowercase();
        self.get(container::TYPES, &decompose::scoped("default", &ext))
    }

    /// Whether the entries hold a presentation (a peer has seeded them).
    pub fn is_seeded(&self) -> bool {
        self.get(container::META, "format").is_some()
    }

    /// The layout the entries are in (format 1 when not seeded).
    pub fn layout(&self) -> Result<Layout> {
        self.check_format()?;
        let format = self
            .get(container::META, "format")
            .and_then(|v| v.trim().parse::<u32>().ok())
            .unwrap_or(1);
        // Format 0 was never written; read it as the first layout.
        Ok(Layout::from_format(format).unwrap_or_default())
    }
}

/// The CRDT state a collaborative presentation reflects.
#[derive(Clone, Debug, Default)]
pub(crate) struct Mirror {
    entries: Entries,
    /// The layout this presentation writes.
    layout: Layout,
    /// Part identities at the last exchange with the maps.
    synced: HashMap<String, (bool, usize)>,
    /// Every part is written again at the next exchange (an upgrade to a
    /// new layout); `synced` still names the parts the maps hold, so parts
    /// deleted meanwhile are removed from them.
    rewrite: bool,
}

/// Collects changes that move the mirror to a new state.
struct Diff<'a> {
    entries: &'a Entries,
    changes: Vec<CollabChange>,
}

impl Diff<'_> {
    fn set(&mut self, container: &str, key: &str, value: Option<String>) {
        if self.entries.get(container, key) != value.as_deref() {
            self.changes.push(
                EntryChange {
                    container: container.to_owned(),
                    key: key.to_owned(),
                    value,
                }
                .into(),
            );
        }
    }

    fn text(&mut self, key: &str, edit: TextEdit) {
        self.changes.push(
            TextChange {
                text: key.to_owned(),
                edit,
            }
            .into(),
        );
    }

    /// Makes the shared texts under part `prefix` exactly `items`, writing
    /// each changed text as a delta.
    fn replace_texts(&mut self, prefix: &str, items: Vec<(String, text_layout::SplitBody)>) {
        let keep: BTreeSet<String> = items.iter().map(|(k, _)| scoped(prefix, k)).collect();
        let scope = scoped(prefix, "");
        let stale: Vec<String> = self
            .entries
            .text_keys(&scope)
            .filter(|k| !keep.contains(*k))
            .map(str::to_owned)
            .collect();
        for key in stale {
            self.text(&key, TextEdit::Delete);
        }
        for (item, split) in items {
            let key = scoped(prefix, &item);
            match self.entries.text(&key) {
                Some(old) if old.body == split.body => {}
                // The shared text as the codec writes and reads it back (it
                // normalizes a few shapes concurrent edits can leave, like
                // a missing final paragraph end): owes nothing either.
                Some(old) if text_layout::read_back(old).as_ref() == Some(&split.body) => {}
                Some(old) if old.body.tag == split.body.tag => {
                    let head = (old.body.head != split.body.head).then(|| split.body.head.clone());
                    let delta = text_body::to_utf16(&old.body.chars, &old.body.diff(&split.body));
                    self.text(&key, TextEdit::Update { head, delta });
                }
                _ => {
                    let entry = TextEntry {
                        hash: split.body.hash(),
                        raw: split.raw,
                        body: split.body,
                    };
                    self.text(&key, TextEdit::Set { entry });
                }
            }
        }
    }

    /// Makes the keys under `prefix` exactly `items` (in any order).
    fn replace_scope(&mut self, container: &str, prefix: &str, items: &[(String, String)]) {
        let keep: BTreeSet<String> = items.iter().map(|(k, _)| scoped(prefix, k)).collect();
        let stale: Vec<String> = self
            .entries
            .prefixed(container, &scoped(prefix, ""))
            .map(|(k, _)| k.to_owned())
            .filter(|k| !keep.contains(k))
            .collect();
        for key in stale {
            self.set(container, &key, None);
        }
        for (item, value) in items {
            self.set(container, &scoped(prefix, item), Some(value.clone()));
        }
    }

    /// Position keys so `order` reads back in this order, reusing keys.
    fn order(&mut self, container: &str, prefix: Option<&str>, order: &[String]) {
        let full = |item: &str| prefix.map_or_else(|| item.to_owned(), |p| scoped(p, item));
        let scope = prefix.map(|p| scoped(p, "")).unwrap_or_default();
        let existing: BTreeMap<String, String> = self
            .entries
            .prefixed(container, &scope)
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        let wanted: Vec<String> = order.iter().map(|item| full(item)).collect();
        let keep: BTreeSet<&String> = wanted.iter().collect();
        let stale: Vec<String> = existing
            .keys()
            .filter(|k| !keep.contains(k))
            .cloned()
            .collect();
        for key in stale {
            self.set(container, &key, None);
        }
        for (key, position) in order::reorder_keys(&existing, &wanted) {
            self.set(container, &key, Some(position));
        }
    }

    /// Removes every entry of a deleted part.
    fn remove_part(&mut self, name: &str, main: &str) {
        self.set(container::PARTS, name, None);
        self.set(container::OPC_ASSETS, name, None);
        let prefix = scoped(name, "");
        for c in [container::RELS, container::SHAPES, container::SHAPE_ORDER] {
            let stale: Vec<String> = self
                .entries
                .prefixed(c, &prefix)
                .map(|(k, _)| k.to_owned())
                .collect();
            for key in stale {
                self.set(c, &key, None);
            }
        }
        let stale: Vec<String> = self.entries.text_keys(&prefix).map(str::to_owned).collect();
        for key in stale {
            self.text(&key, TextEdit::Delete);
        }
        if name == main {
            for c in [container::SLIDES, container::SLIDE_ORDER] {
                let stale: Vec<String> = self.entries.keys(c).map(str::to_owned).collect();
                for key in stale {
                    self.set(c, &key, None);
                }
            }
        }
    }
}

impl Presentation {
    /// Starts collaborative editing of an opened file: from now on new parts
    /// and ids are random (seeded with `seed`, unique per peer), and the
    /// first [`Presentation::collab_changes`] reports every entry, which seeds
    /// the shared maps.
    pub fn enable_collab(&mut self, seed: u64) {
        self.enable_collab_with(seed, Layout::default());
    }

    /// [`Presentation::enable_collab`], seeding the maps in `layout`.
    pub fn enable_collab_with(&mut self, seed: u64, layout: Layout) {
        self.use_random_ids(seed);
        self.collab = Some(Arc::new(Mirror {
            layout,
            ..Mirror::default()
        }));
    }

    /// Moves shared maps in an older format to the newest one
    /// ([`FORMAT_VERSION`]): the next [`Presentation::collab_changes`] writes
    /// the new format, every slide shape's text bodies as shared texts, the
    /// shapes with placeholders, and every binary part as a pending asset in
    /// place of its inline copy. Nothing to do in the newest format already.
    pub fn upgrade_collab_layout(&mut self) -> Result<()> {
        let Some(mirror) = self.collab.clone() else {
            return Err(Error::InvalidEdit(
                "not a collaborative presentation".into(),
            ));
        };
        if mirror.layout == Layout::Assets {
            return Ok(());
        }
        self.rewrite_collab_entries()
    }

    /// Makes the next [`Presentation::collab_changes`] decompose every part
    /// again in the newest layout (moving inline binaries left by an older
    /// peer to `opcAssets`, say).
    pub(crate) fn rewrite_collab_entries(&mut self) -> Result<()> {
        let Some(mirror) = self.collab.clone() else {
            return Err(Error::InvalidEdit(
                "not a collaborative presentation".into(),
            ));
        };
        let mut next = (*mirror).clone();
        next.layout = Layout::Assets;
        next.rewrite = true;
        self.collab = Some(Arc::new(next));
        Ok(())
    }

    /// The layout this presentation writes its shared maps in.
    pub fn collab_layout(&self) -> Option<Layout> {
        self.collab.as_ref().map(|m| m.layout)
    }

    /// Canonical part name of an offloaded binary asset recorded in `opcAssets`
    /// matching `target` (case-insensitively per ECMA-376 OPC), even when its
    /// bytes were intentionally left unhydrated in `self.pkg` (e.g. video/audio).
    pub(crate) fn offloaded_asset_name(&self, target: &str) -> Option<String> {
        let wanted = assets::part_name(target);
        self.collab
            .as_ref()?
            .entries
            .map(container::OPC_ASSETS)
            .keys()
            .find(|key| assets::part_name(key).eq_ignore_ascii_case(&wanted))
            .map(|key| assets::part_name(key))
    }

    fn use_random_ids(&mut self, seed: u64) {
        self.flush();
        self.pkg.use_random_ids(Arc::new(IdSource::new(seed)));
        // Relationships parsed earlier would still number new ids sequentially.
        self.rels.clear();
    }

    /// Opens the presentation the shared maps describe, without the bytes of
    /// any offloaded binary part ([`Presentation::from_entries_with_raw_assets`]).
    pub fn from_entries(entries: Entries, seed: u64) -> Result<Self> {
        Self::from_entries_with_raw_assets(entries, seed, &BTreeMap::new())
    }

    /// Opens the presentation the shared maps describe with the bytes of
    /// the offloaded binary parts in `assets` (part name → bytes). A part
    /// `opcAssets` names that `assets` lacks (a video not worth loading, a
    /// fetch that failed) is left out until [`Presentation::register_asset`]
    /// brings it; nothing reports it as deleted meanwhile.
    pub fn from_entries_with_raw_assets(
        entries: Entries,
        seed: u64,
        assets: &BTreeMap<String, Vec<u8>>,
    ) -> Result<Self> {
        if !entries.is_seeded() {
            return Err(Error::InvalidEdit(
                "the shared presentation is empty".into(),
            ));
        }
        let layout = entries.layout()?;
        let mut pres = Presentation::open(assemble::package(&entries, assets, false)?)?;
        pres.use_random_ids(seed);
        let synced = pres.identities();
        pres.collab = Some(Arc::new(Mirror {
            entries,
            layout,
            synced,
            rewrite: false,
        }));
        Ok(pres)
    }

    /// Hydrates (or replaces) offloaded binary part `part` with `bytes`, as
    /// fetched for its `opcAssets` descriptor. The shared maps already
    /// describe it, so it is not reported as a local change.
    pub fn register_asset(&mut self, part: &str, bytes: Vec<u8>) {
        let name = assets::part_name(part);
        self.pkg.write(&name, bytes, None);
        self.forget(&name);
        self.sync_identity(&name);
    }

    /// Drops offloaded binary part `part` (its `opcAssets` entry is gone).
    /// Not reported as a local change.
    pub fn remove_asset(&mut self, part: &str) {
        let name = assets::part_name(part);
        self.pkg.delete(&name);
        self.forget(&name);
        self.sync_identity(&name);
    }

    /// Records part `name` as the maps hold it now.
    fn sync_identity(&mut self, name: &str) {
        let Some(mirror) = self.collab.as_mut() else {
            return;
        };
        let identity = self.pkg.part_identity(name);
        let mirror = Arc::make_mut(mirror);
        match identity {
            Some(identity) => mirror.synced.insert(name.to_owned(), identity),
            None => mirror.synced.remove(name),
        };
    }

    /// Whether this presentation takes part in collaborative editing.
    pub fn is_collaborative(&self) -> bool {
        self.collab.is_some()
    }

    /// The shared maps as this presentation last exchanged them.
    pub fn collab_entries(&self) -> Option<&Entries> {
        self.collab.as_ref().map(|m| &m.entries)
    }

    fn identities(&self) -> HashMap<String, (bool, usize)> {
        self.pkg
            .part_names()
            .filter(|n| !n.eq_ignore_ascii_case(CONTENT_TYPES_PART))
            .filter_map(|n| Some((n.to_owned(), self.pkg.part_identity(n)?)))
            .collect()
    }

    /// The entry changes that bring the shared maps up to date with local
    /// edits since the last call (every entry on the first call after
    /// [`Presentation::enable_collab`]).
    pub fn collab_changes(&mut self) -> Result<Vec<CollabChange>> {
        let Some(mirror) = self.collab.clone() else {
            return Err(Error::InvalidEdit(
                "not a collaborative presentation".into(),
            ));
        };
        self.flush();
        let main = self.main_part.clone();
        let current = self.identities();
        let mut diff = Diff {
            entries: &mirror.entries,
            changes: Vec::new(),
        };
        diff.set(
            container::META,
            "format",
            Some(mirror.layout.format().to_string()),
        );
        let mut names: Vec<&String> = current.keys().collect();
        names.sort();
        for name in names {
            if !mirror.rewrite && mirror.synced.get(name) == current.get(name) {
                continue;
            }
            let parts = decompose::decompose(self, name, mirror.layout)?;
            if let Some(bytes) = parts.asset {
                // An inline copy from an older format goes; the bytes go to
                // the writer to store, unless the maps already describe them
                // (an upgrade rewrites parts it has not changed).
                diff.set(container::PARTS, name, None);
                let stored = mirror
                    .entries
                    .get(container::OPC_ASSETS, name)
                    .is_some_and(|value| !assets::is_pending(value));
                let unchanged = mirror.synced.get(name) == current.get(name);
                if !(stored && unchanged) {
                    diff.set(
                        container::OPC_ASSETS,
                        name,
                        Some(assets::encode_pending(&bytes)),
                    );
                }
            }
            if let Some(value) = parts.part {
                diff.set(container::PARTS, name, Some(value));
            }
            if let Some(rels) = parts.rels {
                diff.replace_scope(container::RELS, name, &rels);
            }
            if let Some(shapes) = parts.shapes {
                diff.replace_scope(container::SHAPES, name, &shapes);
                let order: Vec<String> = shapes.into_iter().map(|(k, _)| k).collect();
                diff.order(container::SHAPE_ORDER, Some(name), &order);
            }
            if let Some(texts) = parts.texts {
                diff.replace_texts(name, texts);
            }
            if let Some(slides) = parts.slides {
                let refs: BTreeMap<&str, &str> = slides
                    .iter()
                    .map(|(id, rid)| (id.as_str(), rid.as_str()))
                    .collect();
                let stale: Vec<String> = mirror
                    .entries
                    .keys(container::SLIDES)
                    .filter(|id| !refs.contains_key(id))
                    .map(str::to_owned)
                    .collect();
                for id in stale {
                    diff.set(container::SLIDES, &id, None);
                }
                for (id, rid) in &refs {
                    diff.set(container::SLIDES, id, Some((*rid).to_owned()));
                }
                let order: Vec<String> = slides.into_iter().map(|(id, _)| id).collect();
                diff.order(container::SLIDE_ORDER, None, &order);
            }
        }
        for name in mirror.synced.keys() {
            if !current.contains_key(name) {
                diff.remove_part(name, &main);
            }
        }
        let types = decompose::content_types(&self.pkg);
        let wanted: BTreeMap<&str, &str> = types
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let stale: Vec<String> = mirror
            .entries
            .keys(container::TYPES)
            .filter(|k| !wanted.contains_key(k))
            .map(str::to_owned)
            .collect();
        for key in stale {
            diff.set(container::TYPES, &key, None);
        }
        for (key, ct) in wanted {
            diff.set(container::TYPES, key, Some(ct.to_owned()));
        }

        let changes = diff.changes;
        let mut next = (*mirror).clone();
        next.entries.apply(&changes)?;
        next.synced = current;
        next.rewrite = false;
        self.collab = Some(Arc::new(next));
        Ok(changes)
    }

    /// Applies entry changes made by other peers (or by undo/redo of the
    /// shared maps), rebuilding the parts they touch.
    ///
    /// On an error nothing changes here, but the shared maps already hold
    /// the changes: the caller should reopen from them
    /// ([`Presentation::from_entries`]) rather than keep editing.
    pub fn apply_collab_changes(&mut self, changes: &[CollabChange]) -> Result<EditResult> {
        let Some(mirror) = self.collab.clone() else {
            return Err(Error::InvalidEdit(
                "not a collaborative presentation".into(),
            ));
        };
        self.flush();
        let before = self.clone();
        let mut next = (*mirror).clone();
        next.entries.apply(changes)?;
        // Another peer may have moved the maps to a layout this engine
        // can't read (refused), or to format 2 (followed from now on).
        let layout = next.entries.layout()?;
        // An upgrade this peer hasn't written yet (the maps still say
        // format 1) stands.
        if next.entries.is_seeded() {
            next.layout = next.layout.max(layout);
        }
        let main = assemble::main_part(&next.entries).unwrap_or_else(|| self.main_part.clone());
        let mut affected = BTreeSet::new();
        let mut asset_parts = BTreeSet::new();
        let mut types_changed = false;
        for change in changes {
            let (container_name, key) = match change {
                CollabChange::Entry(c) => (c.container.as_str(), c.key.as_str()),
                CollabChange::Text(c) => (container::TEXT, c.text.as_str()),
            };
            if container_name == container::OPC_ASSETS {
                asset_parts.insert(assets::part_name(key));
                continue;
            }
            match assemble::affected_part(container_name, key, &main) {
                Some(part) => {
                    affected.insert(part);
                }
                None => types_changed |= container_name == container::TYPES,
            }
        }
        for name in &affected {
            match assemble::part(&next.entries, name, Some(&main))? {
                Some(bytes) => self.pkg.write(name, bytes, None),
                // An offloaded part keeps the bytes it was hydrated with.
                None if next.entries.get(container::OPC_ASSETS, name).is_some() => {}
                None => self.pkg.delete(name),
            }
        }
        // A descriptor's bytes come through `register_asset`; a pending value
        // (between engines that skip storage) carries them; a removed entry
        // takes the part with it.
        for name in &asset_parts {
            match next.entries.get(container::OPC_ASSETS, name) {
                Some(value) => {
                    if let Some(bytes) = assets::decode_pending(value) {
                        self.pkg.write(name, bytes, None);
                    }
                }
                None => self.pkg.delete(name),
            }
        }
        affected.extend(asset_parts);
        if types_changed || !affected.is_empty() {
            let types = ContentTypes::parse(&assemble::content_types(&next.entries))?;
            self.pkg.set_content_types(types);
        }
        for name in &affected {
            self.forget(name);
            if let Some(source) = assemble::source_of(name) {
                self.forget(&source);
            }
        }
        self.reload_structure()?;
        let current = self.identities();
        for name in &affected {
            match current.get(name) {
                Some(identity) => next.synced.insert(name.clone(), *identity),
                None => next.synced.remove(name),
            };
        }
        self.collab = Some(Arc::new(next));
        Ok(crate::edit::diff(&before, self))
    }
}

#[cfg(test)]
mod test;
