//! The closed vocabularies outlines report (text directions, chart kinds,
//! effect presets...). Each keeps a name it does not know as
//! `Unrecognized`, written back exactly as it came, so a value from a newer
//! file never fails to serialize and is never dropped.

use serde::Serialize;
use std::str::FromStr;
use strum::{EnumString, IntoStaticStr};

/// The TypeScript face of an `Unrecognized` name: any string, while the
/// known names still autocomplete (`'top' | 'middle' | (string & {})`).
#[cfg(feature = "typescript")]
pub struct UnrecognizedName;

#[cfg(feature = "typescript")]
impl specta::Type for UnrecognizedName {
    fn definition(_: &mut specta::Types) -> specta::datatype::DataType {
        specta::datatype::DataType::Reference(specta_typescript::define("string & {}"))
    }
}

/// Parses a name, keeping one it does not know as `unrecognized`.
fn named<Name: FromStr>(name: &str, unrecognized: fn(String) -> Name) -> Name {
    name.parse()
        .unwrap_or_else(|_| unrecognized(name.to_owned()))
}

macro_rules! from_name {
    ($name:ident) => {
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.name())
            }
        }

        impl $name {
            /// The value with this name, or `Unrecognized` with it.
            pub fn from_name(name: &str) -> Self {
                named(name, $name::Unrecognized)
            }

            /// The name as written on the wire.
            pub fn name(&self) -> &str {
                match self {
                    $name::Unrecognized(name) => name,
                    known => known.into(),
                }
            }
        }
    };
}

/// Text direction (`ST_TextVerticalType`), as `formatBody` takes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, EnumString, IntoStaticStr)]
#[cfg_attr(test, derive(strum::EnumIter))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum TextDirectionName {
    /// Horizontal (outlines leave the field out instead).
    Horz,
    /// Rotated 90° clockwise.
    Vert,
    /// Rotated 270°.
    Vert270,
    /// Stacked letters, lines left to right.
    WordArtVert,
    /// East Asian vertical.
    EaVert,
    /// Mongolian vertical.
    MongolianVert,
    /// Stacked letters, lines right to left.
    WordArtVertRtl,
    /// A direction the engine has no name for, as written.
    #[serde(untagged)]
    #[strum(default)]
    Unrecognized(#[cfg_attr(feature = "typescript", specta(type = UnrecognizedName))] String),
}
from_name!(TextDirectionName);

/// Vertical alignment of a table cell's text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, EnumString, IntoStaticStr)]
#[cfg_attr(test, derive(strum::EnumIter))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum CellAnchor {
    /// Top.
    Top,
    /// Middle.
    Middle,
    /// Bottom.
    Bottom,
    /// An anchor the engine has no name for, as written.
    #[serde(untagged)]
    #[strum(default)]
    Unrecognized(#[cfg_attr(feature = "typescript", specta(type = UnrecognizedName))] String),
}
from_name!(CellAnchor);

/// A chart's first plot type.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, EnumString, IntoStaticStr)]
#[cfg_attr(test, derive(strum::EnumIter))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum ChartKind {
    /// Horizontal bars.
    Bar,
    /// Vertical bars.
    Column,
    /// Line.
    Line,
    /// Pie (including bar-of-pie and pie-of-pie).
    Pie,
    /// Doughnut.
    Doughnut,
    /// Area.
    Area,
    /// Scatter.
    Scatter,
    /// Radar.
    Radar,
    /// Bubble.
    Bubble,
    /// Stock.
    Stock,
    /// Surface.
    Surface,
    /// No plot the engine reads (or none at all).
    Other,
    /// A kind the engine has no name for, as written.
    #[serde(untagged)]
    #[strum(default)]
    Unrecognized(#[cfg_attr(feature = "typescript", specta(type = UnrecognizedName))] String),
}
from_name!(ChartKind);

/// How a bar, line, or area chart's series combine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, EnumString, IntoStaticStr)]
#[cfg_attr(test, derive(strum::EnumIter))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum ChartGrouping {
    /// Side by side.
    Clustered,
    /// Stacked.
    Stacked,
    /// Stacked to 100%.
    PercentStacked,
    /// Lines or areas drawn independently.
    Standard,
    /// A grouping the engine has no name for, as written.
    #[serde(untagged)]
    #[strum(default)]
    Unrecognized(#[cfg_attr(feature = "typescript", specta(type = UnrecognizedName))] String),
}
from_name!(ChartGrouping);

/// Where a chart's legend sits.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, EnumString, IntoStaticStr)]
#[cfg_attr(test, derive(strum::EnumIter))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum LegendPosition {
    /// Right.
    Right,
    /// Left.
    Left,
    /// Top.
    Top,
    /// Bottom.
    Bottom,
    /// Top right corner.
    TopRight,
    /// A position the engine has no name for, as written.
    #[serde(untagged)]
    #[strum(default)]
    Unrecognized(#[cfg_attr(feature = "typescript", specta(type = UnrecognizedName))] String),
}
from_name!(LegendPosition);

/// What a media shape plays.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, EnumString, IntoStaticStr)]
#[cfg_attr(test, derive(strum::EnumIter))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum MediaKind {
    /// A video.
    Video,
    /// A sound.
    Audio,
    /// A clip the engine has no name for, as written.
    #[serde(untagged)]
    #[strum(default)]
    Unrecognized(#[cfg_attr(feature = "typescript", specta(type = UnrecognizedName))] String),
}
from_name!(MediaKind);

/// Horizontal alignment of a paragraph.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, EnumString, IntoStaticStr)]
#[cfg_attr(test, derive(strum::EnumIter))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum ParagraphAlign {
    /// Left.
    Left,
    /// Centered.
    Center,
    /// Right.
    Right,
    /// Justified.
    Justify,
    /// Distributed (letters spread to fill the line).
    Distributed,
    /// An alignment the engine has no name for, as written.
    #[serde(untagged)]
    #[strum(default)]
    Unrecognized(#[cfg_attr(feature = "typescript", specta(type = UnrecognizedName))] String),
}
from_name!(ParagraphAlign);

/// A picture's recolor, as `setPictureFormat` takes it. Duotones carry
/// their colors (`duotone:#1F3864`, `duotone:#000000,#FFC000`) and come back
/// as `Unrecognized`, spelled exactly as `setPictureFormat` takes them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, EnumString, IntoStaticStr)]
#[cfg_attr(test, derive(strum::EnumIter))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum PictureRecolor {
    /// No recolor.
    None,
    /// Grayscale.
    Grayscale,
    /// Sepia.
    Sepia,
    /// Washout.
    Washout,
    /// Black and white at a 50% threshold.
    BlackWhite,
    /// Black and white at 25%.
    BlackWhite25,
    /// Black and white at 75%.
    BlackWhite75,
    /// A duotone, or a recolor the engine has no name for, as written.
    #[serde(untagged)]
    #[strum(default)]
    Unrecognized(#[cfg_attr(feature = "typescript", specta(type = UnrecognizedName))] String),
}
from_name!(PictureRecolor);

/// Whether a shadow falls outside or inside the shape.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, EnumString, IntoStaticStr)]
#[cfg_attr(test, derive(strum::EnumIter))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum ShadowKind {
    /// Outer shadow.
    Outer,
    /// Inner shadow.
    Inner,
    /// A shadow the engine has no name for, as written.
    #[serde(untagged)]
    #[strum(default)]
    Unrecognized(#[cfg_attr(feature = "typescript", specta(type = UnrecognizedName))] String),
}
from_name!(ShadowKind);

/// A shadow from PowerPoint's gallery.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, EnumString, IntoStaticStr)]
#[cfg_attr(test, derive(strum::EnumIter))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum ShadowPreset {
    /// Outer, offset bottom right.
    OuterBottomRight,
    /// Outer, offset bottom.
    OuterBottom,
    /// Outer, offset bottom left.
    OuterBottomLeft,
    /// Outer, offset right.
    OuterRight,
    /// Outer, centered.
    OuterCenter,
    /// Outer, offset left.
    OuterLeft,
    /// Outer, offset top right.
    OuterTopRight,
    /// Outer, offset top.
    OuterTop,
    /// Outer, offset top left.
    OuterTopLeft,
    /// Inner, top left.
    InnerTopLeft,
    /// Inner, top.
    InnerTop,
    /// Inner, top right.
    InnerTopRight,
    /// Inner, left.
    InnerLeft,
    /// Inner, centered.
    InnerCenter,
    /// Inner, right.
    InnerRight,
    /// Inner, bottom left.
    InnerBottomLeft,
    /// Inner, bottom.
    InnerBottom,
    /// Inner, bottom right.
    InnerBottomRight,
    /// Perspective, upper left.
    PerspectiveUpperLeft,
    /// Perspective, upper right.
    PerspectiveUpperRight,
    /// Perspective, below.
    PerspectiveBelow,
    /// Perspective, lower left.
    PerspectiveLowerLeft,
    /// Perspective, lower right.
    PerspectiveLowerRight,
    /// A preset the engine has no name for, as written.
    #[serde(untagged)]
    #[strum(default)]
    Unrecognized(#[cfg_attr(feature = "typescript", specta(type = UnrecognizedName))] String),
}
from_name!(ShadowPreset);

/// A reflection from PowerPoint's gallery.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, EnumString, IntoStaticStr)]
#[cfg_attr(test, derive(strum::EnumIter))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum ReflectionPreset {
    /// Tight, touching.
    TightTouching,
    /// Half, touching.
    HalfTouching,
    /// Full, touching.
    FullTouching,
    /// Tight, 4 pt offset.
    #[serde(rename = "tight4pt")]
    #[strum(serialize = "tight4pt")]
    Tight4pt,
    /// Half, 4 pt offset.
    #[serde(rename = "half4pt")]
    #[strum(serialize = "half4pt")]
    Half4pt,
    /// Full, 4 pt offset.
    #[serde(rename = "full4pt")]
    #[strum(serialize = "full4pt")]
    Full4pt,
    /// Tight, 8 pt offset.
    #[serde(rename = "tight8pt")]
    #[strum(serialize = "tight8pt")]
    Tight8pt,
    /// Half, 8 pt offset.
    #[serde(rename = "half8pt")]
    #[strum(serialize = "half8pt")]
    Half8pt,
    /// Full, 8 pt offset.
    #[serde(rename = "full8pt")]
    #[strum(serialize = "full8pt")]
    Full8pt,
    /// A preset the engine has no name for, as written.
    #[serde(untagged)]
    #[strum(default)]
    Unrecognized(#[cfg_attr(feature = "typescript", specta(type = UnrecognizedName))] String),
}
from_name!(ReflectionPreset);

/// The group a table style belongs to in PowerPoint's gallery.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, EnumString, IntoStaticStr)]
#[cfg_attr(test, derive(strum::EnumIter))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum TableStyleCategory {
    /// Defined in the deck (`tableStyles.xml`).
    Custom,
    /// Built-in light styles.
    Light,
    /// Built-in medium styles.
    Medium,
    /// Built-in dark styles.
    Dark,
    /// A category the engine has no name for, as written.
    #[serde(untagged)]
    #[strum(default)]
    Unrecognized(#[cfg_attr(feature = "typescript", specta(type = UnrecognizedName))] String),
}
from_name!(TableStyleCategory);

/// How a shape, line, or background is painted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, EnumString, IntoStaticStr)]
#[cfg_attr(test, derive(strum::EnumIter))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum FillKind {
    /// No paint.
    None,
    /// One color.
    Solid,
    /// A gradient.
    Gradient,
    /// A two-color pattern.
    Pattern,
    /// A picture.
    Picture,
    /// The enclosing group's fill.
    Group,
    /// A paint the engine has no name for, as written.
    #[serde(untagged)]
    #[strum(default)]
    Unrecognized(#[cfg_attr(feature = "typescript", specta(type = UnrecognizedName))] String),
}
from_name!(FillKind);

#[cfg(test)]
mod test;
