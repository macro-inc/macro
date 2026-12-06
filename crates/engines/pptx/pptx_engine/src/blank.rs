//! A new, empty presentation: 16:9, the Office theme, one slide master with
//! the standard eleven layouts, and one Title Slide.
//!
//! The package is written from text templates (`blank/*.xml`) and a table of
//! layouts, never from a stored binary, and has no timestamps or random ids,
//! so every blank deck is byte-for-byte the same.

use crate::error::Result;
use crate::zip::{WriteData, Writer};

const NS: &str = concat!(
    r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#
);
const XML_DECLARATION: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const RELATIONSHIP: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const CONTENT_TYPE: &str = "application/vnd.openxmlformats-officedocument";

const THEME: &str = include_str!("blank/theme.xml");
const MASTER: &str = include_str!("blank/master.xml");
const PRESENTATION: &str = include_str!("blank/presentation.xml");
const PRESENTATION_PROPERTIES: &str = include_str!("blank/presProps.xml");
const VIEW_PROPERTIES: &str = include_str!("blank/viewProps.xml");
const TABLE_STYLES: &str = include_str!("blank/tableStyles.xml");
const APP_PROPERTIES: &str = include_str!("blank/app.xml");

/// Width and height of a 16:9 slide, in EMU.
pub const SLIDE_SIZE: (i64, i64) = (12_192_000, 6_858_000);

/// Id of the blank deck's slide master; its layouts follow it.
const MASTER_ID: u64 = 2_147_483_648;

/// Id of the blank deck's one slide.
pub const FIRST_SLIDE_ID: u32 = 256;

/// A rectangle in EMU: x, y, width, height.
type Frame = (i64, i64, i64, i64);

/// What a placeholder holds.
#[derive(Clone, Copy)]
enum Role {
    Title,
    CenteredTitle,
    Subtitle,
    /// Any content: text, a table, a chart or a picture.
    Content,
    /// Text only.
    Text,
    Picture,
}

/// Formatting a layout gives its placeholder over the master's.
#[derive(Clone, Copy, Default)]
struct Look {
    /// Font size in hundredths of a point.
    size: Option<u32>,
    /// Text anchored to the bottom of the box.
    bottom: bool,
    centered: bool,
    no_bullets: bool,
    bold: bool,
    /// East Asian vertical text.
    vertical: bool,
}

/// One placeholder of a layout.
struct Placeholder {
    role: Role,
    /// The `idx` that ties a slide's placeholder to this one (none for the title).
    index: Option<u32>,
    /// `half` or `quarter` for side-by-side content.
    size: Option<&'static str>,
    /// Where it sits; `None` inherits the master's frame.
    frame: Option<Frame>,
    look: Look,
    name: &'static str,
    prompt: &'static str,
}

/// One slide layout.
struct Layout {
    name: &'static str,
    /// The `ST_SlideLayoutType` value.
    kind: &'static str,
    placeholders: Vec<Placeholder>,
}

const TITLE_PROMPT: &str = "Click to edit Master title style";
const TEXT_PROMPT: &str = "Click to edit Master text styles";

fn title(frame: Option<Frame>, look: Look) -> Placeholder {
    Placeholder {
        role: Role::Title,
        index: None,
        size: None,
        frame,
        look,
        name: "Title",
        prompt: TITLE_PROMPT,
    }
}

fn content(
    index: u32,
    size: Option<&'static str>,
    frame: Option<Frame>,
    look: Look,
) -> Placeholder {
    Placeholder {
        role: Role::Content,
        index: Some(index),
        size,
        frame,
        look,
        name: "Content Placeholder",
        prompt: TEXT_PROMPT,
    }
}

fn text(index: u32, size: Option<&'static str>, frame: Frame, look: Look) -> Placeholder {
    Placeholder {
        role: Role::Text,
        name: "Text Placeholder",
        ..content(index, size, Some(frame), look)
    }
}

/// The standard eleven layouts of PowerPoint's 16:9 Office Theme.
fn layouts() -> Vec<Layout> {
    let caption_title = Look {
        size: Some(3200),
        bottom: true,
        ..Look::default()
    };
    let caption_text = Look {
        size: Some(1600),
        no_bullets: true,
        ..Look::default()
    };
    let heading = Look {
        size: Some(2400),
        bottom: true,
        no_bullets: true,
        bold: true,
        ..Look::default()
    };
    let vertical = Look {
        vertical: true,
        ..Look::default()
    };
    vec![
        Layout {
            name: "Title Slide",
            kind: "title",
            placeholders: vec![
                Placeholder {
                    role: Role::CenteredTitle,
                    index: None,
                    size: None,
                    frame: Some((1_524_000, 1_122_363, 9_144_000, 2_387_600)),
                    look: Look {
                        size: Some(6000),
                        bottom: true,
                        centered: true,
                        ..Look::default()
                    },
                    name: "Title",
                    prompt: TITLE_PROMPT,
                },
                Placeholder {
                    role: Role::Subtitle,
                    index: Some(1),
                    size: None,
                    frame: Some((1_524_000, 3_602_038, 9_144_000, 1_655_762)),
                    look: Look {
                        size: Some(2400),
                        centered: true,
                        no_bullets: true,
                        ..Look::default()
                    },
                    name: "Subtitle",
                    prompt: "Click to edit Master subtitle style",
                },
            ],
        },
        Layout {
            name: "Title and Content",
            kind: "obj",
            placeholders: vec![
                title(None, Look::default()),
                content(1, None, None, Look::default()),
            ],
        },
        Layout {
            name: "Section Header",
            kind: "secHead",
            placeholders: vec![
                title(
                    Some((831_850, 1_709_738, 10_515_600, 2_852_737)),
                    Look {
                        size: Some(6000),
                        bottom: true,
                        ..Look::default()
                    },
                ),
                text(
                    1,
                    None,
                    (831_850, 4_589_463, 10_515_600, 1_500_187),
                    Look {
                        size: Some(2400),
                        no_bullets: true,
                        ..Look::default()
                    },
                ),
            ],
        },
        Layout {
            name: "Two Content",
            kind: "twoObj",
            placeholders: vec![
                title(None, Look::default()),
                content(
                    1,
                    Some("half"),
                    Some((838_200, 1_825_625, 5_181_600, 4_351_338)),
                    Look::default(),
                ),
                content(
                    2,
                    Some("half"),
                    Some((6_172_200, 1_825_625, 5_181_600, 4_351_338)),
                    Look::default(),
                ),
            ],
        },
        Layout {
            name: "Comparison",
            kind: "twoTxTwoObj",
            placeholders: vec![
                title(
                    Some((839_788, 365_125, 10_515_600, 1_325_563)),
                    Look::default(),
                ),
                text(1, None, (839_788, 1_681_163, 5_157_787, 823_912), heading),
                content(
                    2,
                    Some("half"),
                    Some((839_788, 2_505_075, 5_157_787, 3_684_588)),
                    Look::default(),
                ),
                text(
                    3,
                    Some("quarter"),
                    (6_172_200, 1_681_163, 5_183_188, 823_912),
                    heading,
                ),
                content(
                    4,
                    Some("quarter"),
                    Some((6_172_200, 2_505_075, 5_183_188, 3_684_588)),
                    Look::default(),
                ),
            ],
        },
        Layout {
            name: "Title Only",
            kind: "titleOnly",
            placeholders: vec![title(None, Look::default())],
        },
        Layout {
            name: "Blank",
            kind: "blank",
            placeholders: vec![],
        },
        Layout {
            name: "Content with Caption",
            kind: "objTx",
            placeholders: vec![
                title(
                    Some((839_788, 457_200, 3_932_237, 1_600_200)),
                    caption_title,
                ),
                content(
                    1,
                    None,
                    Some((5_183_188, 987_425, 6_172_200, 4_873_625)),
                    Look {
                        size: Some(3200),
                        ..Look::default()
                    },
                ),
                text(
                    2,
                    Some("half"),
                    (839_788, 2_057_400, 3_932_237, 3_811_588),
                    caption_text,
                ),
            ],
        },
        Layout {
            name: "Picture with Caption",
            kind: "picTx",
            placeholders: vec![
                title(
                    Some((839_788, 457_200, 3_932_237, 1_600_200)),
                    caption_title,
                ),
                Placeholder {
                    role: Role::Picture,
                    index: Some(1),
                    size: None,
                    frame: Some((5_183_188, 987_425, 6_172_200, 4_873_625)),
                    look: Look {
                        size: Some(3200),
                        no_bullets: true,
                        ..Look::default()
                    },
                    name: "Picture Placeholder",
                    prompt: "Click icon to add picture",
                },
                text(
                    2,
                    Some("half"),
                    (839_788, 2_057_400, 3_932_237, 3_811_588),
                    caption_text,
                ),
            ],
        },
        Layout {
            name: "Title and Vertical Text",
            kind: "vertTx",
            placeholders: vec![
                title(None, Look::default()),
                text(
                    1,
                    None,
                    (838_200, 1_825_625, 10_515_600, 4_351_338),
                    vertical,
                ),
            ],
        },
        Layout {
            name: "Vertical Title and Text",
            kind: "vertTitleAndTx",
            placeholders: vec![
                title(Some((8_724_900, 365_125, 2_628_900, 5_811_838)), vertical),
                text(1, None, (838_200, 365_125, 7_734_300, 5_811_838), vertical),
            ],
        },
    ]
}

/// The date, footer and slide number every layout repeats from the master.
const FOOTERS: &str = concat!(
    r#"<p:sp><p:nvSpPr><p:cNvPr id="90" name="Date Placeholder"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="dt" sz="half" idx="10"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US"/></a:p></p:txBody></p:sp>"#,
    r#"<p:sp><p:nvSpPr><p:cNvPr id="91" name="Footer Placeholder"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="ftr" sz="quarter" idx="11"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US"/></a:p></p:txBody></p:sp>"#,
    r#"<p:sp><p:nvSpPr><p:cNvPr id="92" name="Slide Number Placeholder"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="sldNum" sz="quarter" idx="12"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:fld id="{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}" type="slidenum"><a:rPr lang="en-US"/><a:t>&lt;#&gt;</a:t></a:fld><a:endParaRPr lang="en-US"/></a:p></p:txBody></p:sp>"#,
);

fn placeholder_xml(id: u32, placeholder: &Placeholder) -> String {
    let kind = match placeholder.role {
        Role::Title => Some("title"),
        Role::CenteredTitle => Some("ctrTitle"),
        Role::Subtitle => Some("subTitle"),
        Role::Picture => Some("pic"),
        // A content placeholder takes any content: no type at all.
        Role::Content => None,
        Role::Text => Some("body"),
    };
    let mut ph = String::from("<p:ph");
    if let Some(kind) = kind {
        ph.push_str(&format!(r#" type="{kind}""#));
    }
    if matches!(placeholder.role, Role::Text) && placeholder.look.vertical {
        ph.push_str(r#" orient="vert""#);
    }
    if let Some(size) = placeholder.size {
        ph.push_str(&format!(r#" sz="{size}""#));
    }
    if let Some(index) = placeholder.index {
        ph.push_str(&format!(r#" idx="{index}""#));
    }
    ph.push_str("/>");
    let sp_pr = match placeholder.frame {
        Some((x, y, cx, cy)) => format!(
            r#"<p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm></p:spPr>"#
        ),
        None => "<p:spPr/>".to_owned(),
    };
    let look = placeholder.look;
    let mut body_pr = String::from("<a:bodyPr");
    if look.vertical {
        body_pr.push_str(r#" vert="eaVert""#);
    }
    if look.bottom {
        body_pr.push_str(r#" anchor="b""#);
    }
    body_pr.push_str("/>");
    let mut level = String::new();
    if look.centered {
        level.push_str(r#" algn="ctr""#);
    }
    let level_contents = match (look.no_bullets, look.size, look.bold) {
        (false, None, false) => String::new(),
        (no_bullets, size, bold) => {
            let mut inner = String::new();
            if no_bullets {
                inner.push_str("<a:buNone/>");
            }
            inner.push_str("<a:defRPr");
            if let Some(size) = size {
                inner.push_str(&format!(r#" sz="{size}""#));
            }
            if bold {
                inner.push_str(r#" b="1""#);
            }
            inner.push_str("/>");
            inner
        }
    };
    let list_style = if level.is_empty() && level_contents.is_empty() {
        "<a:lstStyle/>".to_owned()
    } else {
        let left = if look.no_bullets {
            r#" marL="0" indent="0""#
        } else {
            ""
        };
        format!("<a:lstStyle><a:lvl1pPr{left}{level}>{level_contents}</a:lvl1pPr></a:lstStyle>")
    };
    let prompt = placeholder.prompt;
    let name = placeholder.name;
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name} {}"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr>{ph}</p:nvPr></p:nvSpPr>{sp_pr}<p:txBody>{body_pr}{list_style}<a:p><a:r><a:rPr lang="en-US"/><a:t>{prompt}</a:t></a:r></a:p></p:txBody></p:sp>"#,
        id - 1
    )
}

fn layout_xml(layout: &Layout) -> String {
    let shapes: String = (2u32..)
        .zip(&layout.placeholders)
        .map(|(id, placeholder)| placeholder_xml(id, placeholder))
        .collect();
    format!(
        r#"{XML_DECLARATION}<p:sldLayout {NS} type="{}" preserve="1"><p:cSld name="{}"><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>{shapes}{FOOTERS}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#,
        layout.kind, layout.name
    )
}

/// The one slide: a Title Slide with empty title and subtitle.
fn slide_xml() -> String {
    format!(
        r#"{XML_DECLARATION}<p:sld {NS}><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr><p:sp><p:nvSpPr><p:cNvPr id="2" name="Title 1"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="ctrTitle"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US"/></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="Subtitle 2"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="subTitle" idx="1"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US"/></a:p></p:txBody></p:sp></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#
    )
}

fn rels(items: &[(String, &str, String)]) -> String {
    let mut s = format!(
        r#"{XML_DECLARATION}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#
    );
    for (id, kind, target) in items {
        s.push_str(&format!(
            r#"<Relationship Id="{id}" Type="{RELATIONSHIP}/{kind}" Target="{target}"/>"#
        ));
    }
    s.push_str("</Relationships>");
    s
}

fn content_types(layouts: usize) -> String {
    let mut s = format!(
        r#"{XML_DECLARATION}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/>"#
    );
    let mut part = |name: &str, kind: &str| {
        s.push_str(&format!(
            r#"<Override PartName="/{name}" ContentType="{CONTENT_TYPE}.{kind}+xml"/>"#
        ));
    };
    part("ppt/presentation.xml", "presentationml.presentation.main");
    part(
        "ppt/slideMasters/slideMaster1.xml",
        "presentationml.slideMaster",
    );
    for index in 1..=layouts {
        part(
            &format!("ppt/slideLayouts/slideLayout{index}.xml"),
            "presentationml.slideLayout",
        );
    }
    part("ppt/slides/slide1.xml", "presentationml.slide");
    part("ppt/theme/theme1.xml", "theme");
    part("ppt/presProps.xml", "presentationml.presProps");
    part("ppt/viewProps.xml", "presentationml.viewProps");
    part("ppt/tableStyles.xml", "presentationml.tableStyles");
    part("docProps/app.xml", "extended-properties");
    s.push_str("</Types>");
    s
}

/// The bytes of a new, empty presentation.
pub fn blank_deck() -> Result<Vec<u8>> {
    let layouts = layouts();
    let mut files: Vec<(String, String)> = Vec::new();
    files.push(("[Content_Types].xml".into(), content_types(layouts.len())));
    files.push((
        "_rels/.rels".into(),
        format!(
            r#"{XML_DECLARATION}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{RELATIONSHIP}/officeDocument" Target="ppt/presentation.xml"/><Relationship Id="rId2" Type="{RELATIONSHIP}/extended-properties" Target="docProps/app.xml"/></Relationships>"#
        ),
    ));
    files.push(("docProps/app.xml".into(), APP_PROPERTIES.to_owned()));
    files.push((
        "ppt/presentation.xml".into(),
        PRESENTATION.replace("{NS}", NS),
    ));
    files.push((
        "ppt/_rels/presentation.xml.rels".into(),
        rels(&[
            (
                "rId1".into(),
                "slideMaster",
                "slideMasters/slideMaster1.xml".into(),
            ),
            ("rId2".into(), "slide", "slides/slide1.xml".into()),
            ("rId3".into(), "presProps", "presProps.xml".into()),
            ("rId4".into(), "viewProps", "viewProps.xml".into()),
            ("rId5".into(), "theme", "theme/theme1.xml".into()),
            ("rId6".into(), "tableStyles", "tableStyles.xml".into()),
        ]),
    ));
    files.push((
        "ppt/presProps.xml".into(),
        PRESENTATION_PROPERTIES.replace("{NS}", NS),
    ));
    files.push((
        "ppt/viewProps.xml".into(),
        VIEW_PROPERTIES.replace("{NS}", NS),
    ));
    files.push(("ppt/tableStyles.xml".into(), TABLE_STYLES.to_owned()));
    files.push(("ppt/theme/theme1.xml".into(), THEME.to_owned()));
    let layout_ids: String = (1u64..)
        .zip(&layouts)
        .map(|(index, _)| {
            format!(
                r#"<p:sldLayoutId id="{}" r:id="rId{index}"/>"#,
                MASTER_ID + index
            )
        })
        .collect();
    files.push((
        "ppt/slideMasters/slideMaster1.xml".into(),
        MASTER
            .replace("{NS}", NS)
            .replace("{LAYOUT_IDS}", &layout_ids),
    ));
    let mut master_rels: Vec<(String, &str, String)> = (1..=layouts.len())
        .map(|index| {
            (
                format!("rId{index}"),
                "slideLayout",
                format!("../slideLayouts/slideLayout{index}.xml"),
            )
        })
        .collect();
    master_rels.push((
        format!("rId{}", layouts.len() + 1),
        "theme",
        "../theme/theme1.xml".into(),
    ));
    files.push((
        "ppt/slideMasters/_rels/slideMaster1.xml.rels".into(),
        rels(&master_rels),
    ));
    for (index, layout) in (1..).zip(&layouts) {
        files.push((
            format!("ppt/slideLayouts/slideLayout{index}.xml"),
            layout_xml(layout),
        ));
        files.push((
            format!("ppt/slideLayouts/_rels/slideLayout{index}.xml.rels"),
            rels(&[(
                "rId1".into(),
                "slideMaster",
                "../slideMasters/slideMaster1.xml".into(),
            )]),
        ));
    }
    files.push(("ppt/slides/slide1.xml".into(), slide_xml()));
    files.push((
        "ppt/slides/_rels/slide1.xml.rels".into(),
        rels(&[(
            "rId1".into(),
            "slideLayout",
            "../slideLayouts/slideLayout1.xml".into(),
        )]),
    ));
    let mut writer = Writer::new();
    for (name, data) in &files {
        writer.add(
            name,
            WriteData::Fresh {
                data: data.as_bytes(),
                compress: true,
            },
        )?;
    }
    writer.finish()
}

impl crate::Presentation {
    /// A new, empty presentation (see [`blank_deck`]).
    pub fn blank() -> Result<Self> {
        Self::open(blank_deck()?)
    }
}

#[cfg(test)]
mod test;
