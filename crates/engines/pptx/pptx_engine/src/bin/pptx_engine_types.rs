//! Export the JSON the browser worker exchanges with the engine (the `wasm`
//! entry points' arguments and results) as TypeScript, into
//! `apps/web/src/lib/core/pptx-engine/generated/types.ts`.
//!
//! Run with `just gen-pptx-engine-types` in `apps/web`, or:
//!
//! ```text
//! cargo run -p pptx_native_engine --features typescript --bin pptx_engine_types
//! ```

use pptx_engine::collab::{CollabChange, Entries, EntryChange};
use pptx_engine::edit::{
    FindOptions, SmartArtCatalog, SmartArtPreviewPath, SmartArtPreviewSpec, TextMatch,
};
use pptx_engine::geometry::SvgPath;
use pptx_engine::inspect::{
    DeckOutline, LinkRegion, ShapeGeometryInfo, SlideOutline, TextLayoutInfo,
};
use pptx_engine::model::embedded_fonts::{EmbeddedFont, FontResolution};
use pptx_engine::{EditOp, EditResult};
use rootcause::Report;
use specta::Types;
use specta::datatype::{DataType, Fields, NamedReferenceType, Primitive, Reference};
use specta_typescript::Typescript;
use specta_typescript::semantic::Configuration;
use std::fs;
use std::path::Path;

// `specta_serde`'s spelling of the field attribute; the crate is pinned.
const FIELD_SKIP_SERIALIZING_IF: &str = "serde:field:skip_serializing_if";
const FIELD_HAS_DESERIALIZE_WITH: &str = "serde:field:has_deserialize_with";

fn main() -> Result<(), Report> {
    // What the `wasm` entry points read and return; everything else is
    // reached from these.
    let types = Types::default()
        .register::<DeckOutline>()
        .register::<SlideOutline>()
        .register::<TextLayoutInfo>()
        .register::<ShapeGeometryInfo>()
        .register::<LinkRegion>()
        .register::<EditOp>()
        .register::<EditResult>()
        .register::<Entries>()
        .register::<EntryChange>()
        .register::<CollabChange>()
        .register::<EmbeddedFont>()
        .register::<FontResolution>()
        .register::<FindOptions>()
        .register::<TextMatch>()
        .register::<SvgPath>()
        .register::<SmartArtCatalog>()
        .register::<SmartArtPreviewSpec>()
        .register::<SmartArtPreviewPath>();
    let types = written_only(types);
    let types = indexes_as_numbers(types);
    // serde_json writes a non-finite float as `null`; the engine's
    // coordinates and sizes are always finite, so a float is a `number`.
    let types = Configuration::empty()
        .enable_lossless_floats()
        .apply_types(&types)
        .into_owned();
    let output = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../apps/web/src/lib/core/pptx-engine/generated/types.ts");

    let generated = Typescript::default()
        .export(&types, specta_serde::Format)
        .map_err(|error| rootcause::report!("could not export the engine types: {error}"))?;
    let generated = generated
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n");
    let directory = output
        .parent()
        .ok_or_else(|| rootcause::report!("{} has no directory", output.display()))?;
    fs::create_dir_all(directory)
        .map_err(|error| rootcause::report!("could not create {}: {error}", directory.display()))?;
    fs::write(&output, format!("{generated}\n"))
        .map_err(|error| rootcause::report!("could not write {}: {error}", output.display()))?;
    Ok(())
}

/// The outlines only travel from the engine to the browser, so a field the
/// engine leaves out (`skip_serializing_if`) is simply optional there, and an
/// `Option` it leaves out when `None` is never `null`.
/// `specta_serde::Format` refuses the attribute because it cannot know the
/// type is never read back.
fn written_only(types: Types) -> Types {
    types.map(|mut named| {
        match &mut named.ty {
            Some(DataType::Struct(structure)) => optional_omissions(&mut structure.fields),
            Some(DataType::Enum(enumeration)) => {
                for (_, variant) in &mut enumeration.variants {
                    optional_omissions(&mut variant.fields);
                }
            }
            _ => {}
        }
        named
    })
}

fn optional_omissions(fields: &mut Fields) {
    if let Fields::Named(fields) = fields {
        for (_, field) in &mut fields.fields {
            // The ops' only `deserialize_with`s (`nullable`, `nullable_start`)
            // also accept `null` for the default, for agents; the browser
            // leaves the field out instead, so the wire type is unchanged.
            field.attributes.remove(FIELD_HAS_DESERIALIZE_WITH);
            if field.attributes.remove(FIELD_SKIP_SERIALIZING_IF) {
                field.optional = true;
                // An omitted `None` is never written as `null`.
                field.ty = field.ty.take().map(|ty| match ty {
                    DataType::Nullable(inner) => *inner,
                    ty => ty,
                });
            }
        }
    }
}

/// Indexes and counts are `usize`, which specta refuses (a `u64` can exceed
/// a JavaScript number). The engine's never come near 2^53, and JSON carries
/// them as plain numbers.
fn indexes_as_numbers(types: Types) -> Types {
    types.map(|mut named| {
        if let Some(ty) = &mut named.ty {
            as_numbers(ty);
        }
        named
    })
}

fn as_numbers(ty: &mut DataType) {
    match ty {
        DataType::Primitive(primitive) => {
            if matches!(
                primitive,
                Primitive::usize | Primitive::isize | Primitive::u64 | Primitive::i64
            ) {
                *primitive = Primitive::f64;
            }
        }
        DataType::List(list) => as_numbers(&mut list.ty),
        DataType::Map(map) => {
            as_numbers(map.key_ty_mut());
            as_numbers(map.value_ty_mut());
        }
        DataType::Struct(structure) => fields_as_numbers(&mut structure.fields),
        DataType::Enum(enumeration) => {
            for (_, variant) in &mut enumeration.variants {
                fields_as_numbers(&mut variant.fields);
            }
        }
        DataType::Tuple(tuple) => tuple.elements.iter_mut().for_each(as_numbers),
        DataType::Nullable(inner) => as_numbers(inner),
        DataType::Intersection(parts) => parts.iter_mut().for_each(as_numbers),
        DataType::Reference(Reference::Named(named)) => match &mut named.inner {
            NamedReferenceType::Inline { dt, .. } => as_numbers(dt),
            NamedReferenceType::Reference { generics, .. } => {
                generics
                    .iter_mut()
                    .for_each(|(_, generic)| as_numbers(generic));
            }
            NamedReferenceType::Recursive(_) => {}
        },
        DataType::Generic(_) | DataType::Reference(Reference::Opaque(_)) => {}
    }
}

fn fields_as_numbers(fields: &mut Fields) {
    match fields {
        Fields::Unit => {}
        Fields::Unnamed(unnamed) => unnamed
            .fields
            .iter_mut()
            .filter_map(|field| field.ty.as_mut())
            .for_each(as_numbers),
        Fields::Named(named) => named
            .fields
            .iter_mut()
            .filter_map(|(_, field)| field.ty.as_mut())
            .for_each(as_numbers),
    }
}
