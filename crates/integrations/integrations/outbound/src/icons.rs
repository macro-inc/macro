//! The icon every source falls back to when it has no picture of the
//! vendor's own: a monogram tile of the app's or server's name, generated
//! here as an inline SVG, so an app's icon is never missing. Each source
//! calls these explicitly; nothing fills an icon in behind a source.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use integrations_core::serving::Icon;

#[cfg(test)]
mod test;

/// Tile colors, picked by the name so one app keeps its color.
const TILES: [&str; 8] = [
    "#2563eb", "#7c3aed", "#db2777", "#dc2626", "#d97706", "#059669", "#0891b2", "#4b5563",
];

/// A monogram tile of `name`: its first letter or digit on a colored
/// square, as a `data:image/svg+xml` URL. A name with neither shows `?`.
pub fn monogram(name: &str) -> Icon {
    let initial = name
        .chars()
        .find(|character| character.is_alphanumeric())
        .map_or_else(
            || "?".to_owned(),
            |character| character.to_uppercase().collect(),
        );
    // FNV-1a: stable across builds and processes, unlike the std hasher.
    let hash = name.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    let tile = TILES[hash as usize % TILES.len()];
    let svg = format!(
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">"#,
            r#"<rect width="64" height="64" rx="12" fill="{tile}"/>"#,
            r#"<text x="32" y="32" dy=".35em" text-anchor="middle" "#,
            r#"font-family="system-ui,-apple-system,Segoe UI,Roboto,sans-serif" "#,
            r##"font-size="34" font-weight="600" fill="#fff">{initial}</text></svg>"##
        ),
        tile = tile,
        initial = escape(&initial),
    );
    let url = format!("data:image/svg+xml;base64,{}", STANDARD.encode(svg));
    Icon::parse(&url).unwrap_or_else(|_| unreachable!("a data:image URL is an icon"))
}

/// `vendor` where it is an icon (an absolute `https:` or inline image
/// URL), else the [`monogram`] of `name`.
pub fn vendor_or_monogram(vendor: Option<&str>, name: &str) -> Icon {
    vendor
        .and_then(|url| Icon::parse(url).ok())
        .unwrap_or_else(|| monogram(name))
}

/// `text` safe as SVG character data.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
