use super::*;
use crate::inspect::MediaOutline;
use strum::IntoEnumIterator;

#[test]
fn an_unrecognized_name_is_written_back_as_it_came() {
    assert_eq!(
        serde_json::to_string(&TextDirectionName::from_name("vertSideways")).unwrap(),
        "\"vertSideways\""
    );
    assert_eq!(
        serde_json::to_string(&CellAnchor::from_name("justified")).unwrap(),
        "\"justified\""
    );
    assert_eq!(
        serde_json::to_string(&ChartKind::from_name("sunburst")).unwrap(),
        "\"sunburst\""
    );
    assert_eq!(
        serde_json::to_string(&ChartGrouping::from_name("overlapped")).unwrap(),
        "\"overlapped\""
    );
    assert_eq!(
        serde_json::to_string(&LegendPosition::from_name("bottomLeft")).unwrap(),
        "\"bottomLeft\""
    );
    assert_eq!(
        serde_json::to_string(&MediaKind::from_name("hologram")).unwrap(),
        "\"hologram\""
    );
    assert_eq!(
        serde_json::to_string(&ParagraphAlign::from_name("thaiDistributed")).unwrap(),
        "\"thaiDistributed\""
    );
    assert_eq!(
        serde_json::to_string(&PictureRecolor::from_name("duotone:#000000,#FFC000")).unwrap(),
        "\"duotone:#000000,#FFC000\""
    );
    assert_eq!(
        serde_json::to_string(&ShadowKind::from_name("perspective")).unwrap(),
        "\"perspective\""
    );
    assert_eq!(
        serde_json::to_string(&ShadowPreset::from_name("outerDiagonal")).unwrap(),
        "\"outerDiagonal\""
    );
    assert_eq!(
        serde_json::to_string(&ReflectionPreset::from_name("full16pt")).unwrap(),
        "\"full16pt\""
    );
    assert_eq!(
        serde_json::to_string(&TableStyleCategory::from_name("accent")).unwrap(),
        "\"accent\""
    );
    assert_eq!(
        serde_json::to_string(&FillKind::from_name("blipTile")).unwrap(),
        "\"blipTile\""
    );
}

#[test]
fn an_outline_carries_an_unrecognized_name_into_its_json() {
    let media = MediaOutline {
        kind: MediaKind::from_name("hologram"),
        part: None,
        url: Some("https://example.com/clip".to_owned()),
    };
    assert_eq!(
        serde_json::to_value(&media).unwrap(),
        serde_json::json!({ "kind": "hologram", "url": "https://example.com/clip" })
    );
}

#[test]
fn a_known_name_is_its_variant_and_writes_back_the_same() {
    assert_eq!(
        TextDirectionName::from_name("vert270"),
        TextDirectionName::Vert270
    );
    assert_eq!(
        TextDirectionName::from_name("wordArtVertRtl"),
        TextDirectionName::WordArtVertRtl
    );
    assert_eq!(
        ChartGrouping::from_name("percentStacked"),
        ChartGrouping::PercentStacked
    );
    assert_eq!(
        LegendPosition::from_name("topRight"),
        LegendPosition::TopRight
    );
    assert_eq!(
        PictureRecolor::from_name("blackWhite25"),
        PictureRecolor::BlackWhite25
    );
    assert_eq!(
        ShadowPreset::from_name("perspectiveLowerRight"),
        ShadowPreset::PerspectiveLowerRight
    );
    assert_eq!(
        ReflectionPreset::from_name("tight4pt"),
        ReflectionPreset::Tight4pt
    );
    assert_eq!(ChartKind::from_name("other"), ChartKind::Other);

    assert_eq!(
        serde_json::to_string(&TextDirectionName::Vert270).unwrap(),
        "\"vert270\""
    );
    assert_eq!(
        serde_json::to_string(&PictureRecolor::BlackWhite25).unwrap(),
        "\"blackWhite25\""
    );
    assert_eq!(
        serde_json::to_string(&ReflectionPreset::Full8pt).unwrap(),
        "\"full8pt\""
    );
    assert_eq!(ReflectionPreset::Full8pt.name(), "full8pt");
    assert_eq!(ChartKind::from_name("sunburst").name(), "sunburst");
}

#[test]
fn every_gallery_preset_is_a_named_variant() {
    for preset in crate::edit::effects::SHADOW_PRESETS {
        assert!(
            !matches!(
                ShadowPreset::from_name(preset.name),
                ShadowPreset::Unrecognized(_)
            ),
            "{}",
            preset.name
        );
    }
    for preset in crate::edit::effects::REFLECTION_PRESETS {
        assert!(
            !matches!(
                ReflectionPreset::from_name(preset.name),
                ReflectionPreset::Unrecognized(_)
            ),
            "{}",
            preset.name
        );
    }
}

#[test]
fn every_known_name_is_spelled_the_same_on_the_wire_and_when_read() {
    fn check<Name>(names: impl Iterator<Item = Name>, read: fn(&str) -> Name)
    where
        Name: Serialize + PartialEq + std::fmt::Debug,
    {
        for name in names {
            let wire = serde_json::to_value(&name).unwrap();
            let spelled = wire.as_str().unwrap().to_owned();
            assert_eq!(read(&spelled), name, "{spelled}");
        }
    }
    check(
        TextDirectionName::iter().filter(|n| !matches!(n, TextDirectionName::Unrecognized(_))),
        TextDirectionName::from_name,
    );
    check(
        CellAnchor::iter().filter(|n| !matches!(n, CellAnchor::Unrecognized(_))),
        CellAnchor::from_name,
    );
    check(
        ChartKind::iter().filter(|n| !matches!(n, ChartKind::Unrecognized(_))),
        ChartKind::from_name,
    );
    check(
        ChartGrouping::iter().filter(|n| !matches!(n, ChartGrouping::Unrecognized(_))),
        ChartGrouping::from_name,
    );
    check(
        LegendPosition::iter().filter(|n| !matches!(n, LegendPosition::Unrecognized(_))),
        LegendPosition::from_name,
    );
    check(
        MediaKind::iter().filter(|n| !matches!(n, MediaKind::Unrecognized(_))),
        MediaKind::from_name,
    );
    check(
        ParagraphAlign::iter().filter(|n| !matches!(n, ParagraphAlign::Unrecognized(_))),
        ParagraphAlign::from_name,
    );
    check(
        PictureRecolor::iter().filter(|n| !matches!(n, PictureRecolor::Unrecognized(_))),
        PictureRecolor::from_name,
    );
    check(
        ShadowKind::iter().filter(|n| !matches!(n, ShadowKind::Unrecognized(_))),
        ShadowKind::from_name,
    );
    check(
        ShadowPreset::iter().filter(|n| !matches!(n, ShadowPreset::Unrecognized(_))),
        ShadowPreset::from_name,
    );
    check(
        ReflectionPreset::iter().filter(|n| !matches!(n, ReflectionPreset::Unrecognized(_))),
        ReflectionPreset::from_name,
    );
    check(
        TableStyleCategory::iter().filter(|n| !matches!(n, TableStyleCategory::Unrecognized(_))),
        TableStyleCategory::from_name,
    );
    check(
        FillKind::iter().filter(|n| !matches!(n, FillKind::Unrecognized(_))),
        FillKind::from_name,
    );
}
