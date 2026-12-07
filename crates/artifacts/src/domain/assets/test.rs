use super::*;

/// The web bridge's copy of the requests the scopes count as reads, which
/// decides what needs a gesture; it must match the scopes' own list.
const WEB_POST_READS: &str =
    include_str!("../../../../../apps/web/src/features/block-artifact/bridge/post-reads.json");

#[test]
fn the_bridge_counts_the_same_post_reads_as_the_scopes() {
    let web: Vec<(String, String)> = serde_json::from_str(WEB_POST_READS).unwrap();
    let scopes = agent_correlation::scope::POST_READS
        .iter()
        .map(|(method, path)| ((*method).to_owned(), (*path).to_owned()))
        .collect::<Vec<_>>();
    assert_eq!(web, scopes);
}

#[test]
fn runtime_2_installs_the_sdk_over_the_frame() {
    let script = runtime_script(RuntimeVersion::V2);
    assert!(script.contains("macro:ready"));
    assert!(script.contains("macro:request"));
    assert!(script.contains(".sdk.invalid"));
    assert_ne!(script, runtime_script(RuntimeVersion::V1));
}

#[test]
fn the_frame_stamps_gestures_and_relays_answers() {
    assert!(FRAME_SCRIPT.contains("navigator.userActivation?.isActive === true"));
    assert!(FRAME_SCRIPT.contains("macro:frame:relay"));
}

/// Macro's layer order, which the runtimes write first in every page.
const LAYERS: &str = "@layer macro-defaults, macro-tokens, macro;";

/// The sheet's top-level statements, comments removed: each block's head, or
/// a statement ending in `;`.
fn top_level(sheet: &str) -> Vec<String> {
    let mut text = String::new();
    let mut rest = sheet;
    while let Some(start) = rest.find("/*") {
        text.push_str(&rest[..start]);
        rest = rest[start..]
            .split_once("*/")
            .map_or("", |(_, after)| after);
    }
    text.push_str(rest);

    let mut items = Vec::new();
    let mut depth = 0_u32;
    let mut current = String::new();
    for character in text.chars() {
        match character {
            '{' => {
                if depth == 0 {
                    items.push(current.trim().to_owned());
                    current.clear();
                }
                depth += 1;
            }
            '}' => depth = depth.saturating_sub(1),
            ';' if depth == 0 => {
                current.push(';');
                items.push(current.trim().to_owned());
                current.clear();
            }
            _ if depth == 0 => current.push(character),
            _ => {}
        }
    }
    items
}

#[test]
fn the_stylesheet_ranks_below_everything_the_page_writes() {
    let sheet = stylesheet("1.css").unwrap();
    // Every rule is in one of Macro's layers, declared first in the page, so
    // any rule the page writes itself wins, whatever its layer or specificity.
    assert_eq!(
        top_level(sheet),
        [
            LAYERS,
            "@font-face",
            "@layer macro-defaults",
            "@layer macro"
        ]
    );
    // An embed fits the height of <html>; a viewport height would hold it open.
    assert!(!sheet.contains("vh"));
    assert!(stylesheet("2.css").is_none());
}

#[test]
fn a_series_class_colors_what_it_marks() {
    let sheet = stylesheet("1.css").unwrap();
    // `series-n` only sets `--series`; each rule that draws a series color
    // must read it, or a page that follows the guidance draws grey dots.
    for selector in [
        ".dot {",
        ".progress > span {",
        ".chart .mark {",
        ".chart .line {",
        ".chart .area {",
        ".chart .arc {",
        ".badge.tone {",
        ".chip.tone {",
    ] {
        let start = sheet.find(selector).unwrap_or_else(|| panic!("{selector}"));
        let rule = &sheet[start..start + sheet[start..].find('}').unwrap()];
        assert!(rule.contains("var(--series"), "{selector}");
    }
    // Status, priority and outcome classes set it, so their dots and bars
    // take the meaning color.
    for class in [
        ".status-not-started",
        ".status-in-progress",
        ".status-in-review",
        ".status-completed",
        ".status-canceled",
        ".priority-urgent",
        ".priority-high",
        ".priority-medium",
        ".priority-low",
        ".success",
        ".warning",
        ".failure",
    ] {
        // The rule where the class is a selector of its own, not part of a
        // compound one such as `.badge.success`.
        let sets_series = sheet.match_indices(class).any(|(start, _)| {
            let before = sheet[..start].chars().next_back();
            let after = sheet[start + class.len()..].chars().next();
            let rule = &sheet[start..start + sheet[start..].find('}').unwrap()];
            before.is_some_and(char::is_whitespace)
                && matches!(after, Some(' ' | ','))
                && rule.contains("--series:")
        });
        assert!(sets_series, "{class}");
    }
}

#[test]
fn the_runtimes_put_the_viewers_tokens_in_macros_layer() {
    for runtime in [RuntimeVersion::V1, RuntimeVersion::V2] {
        let script = runtime_script(runtime);
        assert!(script.contains(LAYERS), "{runtime:?}");
        assert!(script.contains("@layer macro-tokens{:root{"), "{runtime:?}");
    }
}

#[test]
fn the_frame_relays_theme_tokens() {
    assert!(FRAME_SCRIPT.contains("tokens: data.tokens"));
    let runtime_1 = runtime_script(RuntimeVersion::V1);
    assert!(runtime_1.contains("data-macro-tokens"));
    assert!(runtime_script(RuntimeVersion::V2).contains("data-macro-tokens"));
}

#[test]
fn the_components_rank_above_macros_stylesheet_and_below_the_page() {
    let script = components_script("1.js").unwrap();
    // The script names Macro's layers and then its own, first in the page,
    // and keeps every rule of its stylesheet inside its own layer.
    assert!(
        script
            .source
            .contains("@layer macro-defaults, macro-tokens, macro, macro-components;")
    );
    assert!(script.source.contains("\"@layer macro-components{"));
    assert!(script.gzip.starts_with(&[0x1f, 0x8b]));
    assert!(components_script("2.js").is_none());
}
