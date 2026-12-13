//! Pure, zero-I/O `.docx` → [`loro::LoroDoc`] and Markdown → [`loro::LoroDoc`] import pipelines
//! delegating canonical `.docx` decomposition to [`docx_engine::collab`] v3 + `opcAssets`.

use std::collections::BTreeMap;

use docx_engine::Document;
use docx_engine::collab::KEY_SEPARATOR;
use docx_engine::collab::loro::write_state_with_assets;
use docx_engine::model::block::IdGen;
use loro::{LoroDoc, LoroMap};
use opc_core::{
    AssetDescriptor, AssetError, AssetStore, ContentType, OpcPackage, PartPath, RelSource, RelType,
    Relationships, XmlFragment,
};

use crate::error::WordError;
use crate::lexical::{LexicalBlock, LexicalDocument, LexicalTextRun};
use crate::schema::{
    FIELD_HASH, FIELD_RAW, GUARD_KEY_MAIN, GUARD_KEY_TYPES, GUARD_PREFIX_PART, GUARD_PREFIX_RELS,
    GUARDS_CONTAINER, document_canonical_hash, loro_err, map_docx_error, part_canonical_hash,
    rels_canonical_hash, types_canonical_hash,
};
use crate::types::{
    DOCUMENT_CONTENT_TYPE, HYPERLINK_REL_TYPE, NUMBERING_CONTENT_TYPE, NUMBERING_REL_TYPE,
    STYLES_CONTENT_TYPE, STYLES_REL_TYPE, TextFormatMask, is_word_content_type,
};

const GUARD_PREFIX_CODE_LANG: &str = "codeLang|";

const MARKDOWN_DOCUMENT_PREFIX: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
    r#"<w:body>"#
);

const MARKDOWN_DOCUMENT_SUFFIX: &str = concat!(
    r#"<w:sectPr>"#,
    r#"<w:pgSz w:w="12240" w:h="15840"/>"#,
    r#"<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/>"#,
    r#"</w:sectPr></w:body></w:document>"#
);

const MARKDOWN_STYLES_XML: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:pPr><w:outlineLvl w:val="0"/></w:pPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:pPr><w:outlineLvl w:val="1"/></w:pPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading3"><w:name w:val="heading 3"/><w:pPr><w:outlineLvl w:val="2"/></w:pPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading4"><w:name w:val="heading 4"/><w:pPr><w:outlineLvl w:val="3"/></w:pPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading5"><w:name w:val="heading 5"/><w:pPr><w:outlineLvl w:val="4"/></w:pPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Heading6"><w:name w:val="heading 6"/><w:pPr><w:outlineLvl w:val="5"/></w:pPr></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/></w:style>"#,
    r#"<w:style w:type="paragraph" w:styleId="Code"><w:name w:val="Code"/><w:rPr><w:rFonts w:ascii="Courier New" w:hAnsi="Courier New"/></w:rPr></w:style>"#,
    r#"</w:styles>"#
);

const MARKDOWN_NUMBERING_XML: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    r#"<w:abstractNum w:abstractNumId="0">"#,
    r#"<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="•"/></w:lvl>"#,
    r#"<w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="○"/></w:lvl>"#,
    r#"<w:lvl w:ilvl="2"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="▪"/></w:lvl>"#,
    r#"<w:lvl w:ilvl="3"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="•"/></w:lvl>"#,
    r#"<w:lvl w:ilvl="4"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="○"/></w:lvl>"#,
    r#"<w:lvl w:ilvl="5"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="▪"/></w:lvl>"#,
    r#"<w:lvl w:ilvl="6"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="•"/></w:lvl>"#,
    r#"<w:lvl w:ilvl="7"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="○"/></w:lvl>"#,
    r#"<w:lvl w:ilvl="8"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="▪"/></w:lvl>"#,
    r#"</w:abstractNum>"#,
    r#"<w:abstractNum w:abstractNumId="1">"#,
    r#"<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl>"#,
    r#"<w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%2."/></w:lvl>"#,
    r#"<w:lvl w:ilvl="2"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%3."/></w:lvl>"#,
    r#"<w:lvl w:ilvl="3"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%4."/></w:lvl>"#,
    r#"<w:lvl w:ilvl="4"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%5."/></w:lvl>"#,
    r#"<w:lvl w:ilvl="5"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%6."/></w:lvl>"#,
    r#"<w:lvl w:ilvl="6"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%7."/></w:lvl>"#,
    r#"<w:lvl w:ilvl="7"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%8."/></w:lvl>"#,
    r#"<w:lvl w:ilvl="8"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%9."/></w:lvl>"#,
    r#"</w:abstractNum>"#,
    r#"<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#,
    r#"<w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>"#,
    r#"</w:numbering>"#
);

/// Imports a `.docx` OPC archive into a canonical v3 [`LoroDoc`], offloading all binary media,
/// embedded fonts, OLE objects, and non-UTF-8 parts through `assets` into `opcAssets`.
pub fn import_docx(
    package_bytes: &[u8],
    assets: &mut dyn AssetStore,
) -> Result<LoroDoc, WordError> {
    let package = OpcPackage::open(package_bytes)?;
    let main_part = package.main_document_part()?;
    let main_ct = package.content_type_of(&main_part).cloned();
    if !main_ct.as_ref().is_some_and(is_word_content_type) {
        return Err(WordError::NotWordDocument {
            part: main_part,
            content_type: main_ct.map(|ct| ct.as_str().to_owned()),
        });
    }

    let docx = Document::open_with_ids(package_bytes.to_vec(), IdGen::prefixed("b"))
        .map_err(map_docx_error)?;
    let state = docx
        .collab_state_with_assets(assets)
        .map_err(map_docx_error)?;

    let doc = LoroDoc::new();
    write_state_with_assets(&doc, &state).map_err(map_docx_error)?;

    // Record lossless RawGuards for unmodified XML parts so no-op round-trips and untouched parts
    // during surgical edits emit byte-for-byte identical OPC parts.
    let guards = doc.get_map(GUARDS_CONTAINER);

    let ct_bytes = package.read_part(&PartPath::content_types())?.into_owned();
    if let Ok(ct_xml) = XmlFragment::from_utf8(ct_bytes) {
        insert_guard(
            &guards,
            GUARD_KEY_TYPES,
            ct_xml.as_str(),
            types_canonical_hash(&state.types).as_str(),
        )?;
    }

    let doc_bytes = package.read_part(&main_part)?.into_owned();
    if let Ok(doc_xml) = XmlFragment::from_utf8(doc_bytes) {
        let shell = state
            .parts
            .get(main_part.as_str())
            .map(String::as_str)
            .unwrap_or_default();
        insert_guard(
            &guards,
            GUARD_KEY_MAIN,
            doc_xml.as_str(),
            document_canonical_hash(shell, &state.blocks).as_str(),
        )?;
    }

    let mut split_parts = std::collections::BTreeSet::new();
    for key in state.parts.keys() {
        if let Some((part, _)) = key.rsplit_once(KEY_SEPARATOR) {
            split_parts.insert(part.to_owned());
        }
    }

    for path in package.part_paths() {
        if path.is_rels_part() {
            let raw_bytes = package.read_part(path)?.into_owned();
            if let Ok(xml) = XmlFragment::from_utf8(raw_bytes) {
                let guard_key = format!("{GUARD_PREFIX_RELS}{}", path.as_str());
                insert_guard(
                    &guards,
                    &guard_key,
                    xml.as_str(),
                    rels_canonical_hash(&state.rels, path.as_str()).as_str(),
                )?;
            }
        } else if split_parts.contains(path.as_str()) {
            let raw_bytes = package.read_part(path)?.into_owned();
            if let Ok(xml) = XmlFragment::from_utf8(raw_bytes) {
                let guard_key = format!("{GUARD_PREFIX_PART}{}", path.as_str());
                insert_guard(
                    &guards,
                    &guard_key,
                    xml.as_str(),
                    part_canonical_hash(&state.parts, path.as_str()).as_str(),
                )?;
            }
        }
    }

    doc.commit();
    Ok(doc)
}

fn insert_guard(guards: &LoroMap, key: &str, raw: &str, hash: &str) -> Result<(), WordError> {
    let entry = guards
        .insert_container(key, LoroMap::new())
        .map_err(loro_err)?;
    entry.insert(FIELD_RAW, raw).map_err(loro_err)?;
    entry.insert(FIELD_HASH, hash).map_err(loro_err)?;
    Ok(())
}

/// Creates a valid `.docx`-exportable canonical v3 [`LoroDoc`] directly from CommonMark / GFM
/// Markdown through the unified [`LexicalDocument`] model.
pub fn import_markdown(md: &str) -> Result<LoroDoc, WordError> {
    let lexical = LexicalDocument::from_markdown(md);
    let main_part = PartPath::parse("/word/document.xml")?;
    let styles_part = PartPath::parse("/word/styles.xml")?;
    let numbering_part = PartPath::parse("/word/numbering.xml")?;
    let main_ct = ContentType::parse(DOCUMENT_CONTENT_TYPE)?;
    let styles_ct = ContentType::parse(STYLES_CONTENT_TYPE)?;
    let numbering_ct = ContentType::parse(NUMBERING_CONTENT_TYPE)?;

    let mut pkg = OpcPackage::new();
    let mut pkg_rels = Relationships::empty(RelSource::Package);
    pkg_rels.add_internal(RelType::office_document(), &main_part, None);
    pkg.set_rels(&pkg_rels);

    let mut doc_rels = Relationships::empty(RelSource::Part(main_part.clone()));
    doc_rels.add_internal(RelType::parse(STYLES_REL_TYPE)?, &styles_part, None);
    doc_rels.add_internal(RelType::parse(NUMBERING_REL_TYPE)?, &numbering_part, None);

    let mut hyperlink_ids: BTreeMap<String, String> = BTreeMap::new();
    let mut code_langs: Vec<(usize, String)> = Vec::new();
    let mut body_xml = String::new();
    for (idx, block) in lexical.blocks.iter().enumerate() {
        if let LexicalBlock::CodeBlock {
            language: Some(lang),
            ..
        } = block
        {
            code_langs.push((idx, lang.clone()));
        }
        serialize_lexical_block(block, &mut doc_rels, &mut hyperlink_ids, &mut body_xml)?;
    }

    let full_doc_xml = format!("{MARKDOWN_DOCUMENT_PREFIX}{body_xml}{MARKDOWN_DOCUMENT_SUFFIX}");
    pkg.write_part(main_part, full_doc_xml.into_bytes(), Some(main_ct))?;
    pkg.write_part(
        styles_part,
        MARKDOWN_STYLES_XML.as_bytes().to_vec(),
        Some(styles_ct),
    )?;
    pkg.write_part(
        numbering_part,
        MARKDOWN_NUMBERING_XML.as_bytes().to_vec(),
        Some(numbering_ct),
    )?;
    pkg.set_rels(&doc_rels);

    let bytes = pkg.save()?;
    let mut no_assets = EmptyAssetStore;
    let doc = import_docx(&bytes, &mut no_assets)?;

    if !code_langs.is_empty() {
        let state =
            docx_engine::collab::loro::read_state_with_assets(&doc).map_err(map_docx_error)?;
        let top = crate::schema::sorted_top_level_blocks(&state);
        let guards = doc.get_map(GUARDS_CONTAINER);
        for (idx, lang) in code_langs {
            if let Some(block) = top.get(idx) {
                guards
                    .insert(
                        &format!("{GUARD_PREFIX_CODE_LANG}{}", block.id.as_str()),
                        lang.as_str(),
                    )
                    .map_err(loro_err)?;
            }
        }
        doc.commit();
    }

    Ok(doc)
}

struct EmptyAssetStore;

impl AssetStore for EmptyAssetStore {
    fn put_asset(
        &mut self,
        _bytes: &[u8],
        _content_type: &ContentType,
    ) -> Result<AssetDescriptor, AssetError> {
        Err(AssetError::Storage(
            "markdown import should not emit binary assets".to_owned(),
        ))
    }

    fn get_asset(
        &self,
        blob_ref: &opc_core::BlobRef,
        _expected_sha256: &opc_core::Sha256Hex,
    ) -> Result<Vec<u8>, AssetError> {
        Err(AssetError::NotFound(blob_ref.clone()))
    }
}

fn serialize_lexical_block(
    block: &LexicalBlock,
    doc_rels: &mut Relationships,
    hyperlink_ids: &mut BTreeMap<String, String>,
    out: &mut String,
) -> Result<(), WordError> {
    match block {
        LexicalBlock::Paragraph { runs } => {
            out.push_str("<w:p>");
            serialize_runs(runs, doc_rels, hyperlink_ids, out)?;
            out.push_str("</w:p>");
        }
        LexicalBlock::Heading { level, runs } => {
            out.push_str(&format!(
                r#"<w:p><w:pPr><w:pStyle w:val="{}"/></w:pPr>"#,
                level.wml_style_id()
            ));
            serialize_runs(runs, doc_rels, hyperlink_ids, out)?;
            out.push_str("</w:p>");
        }
        LexicalBlock::ListItem {
            ordered,
            indent,
            runs,
            ..
        } => {
            let num_id = if *ordered { 2 } else { 1 };
            let ilvl = (*indent).min(8);
            out.push_str(&format!(
                r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{ilvl}"/><w:numId w:val="{num_id}"/></w:numPr></w:pPr>"#
            ));
            serialize_runs(runs, doc_rels, hyperlink_ids, out)?;
            out.push_str("</w:p>");
        }
        LexicalBlock::Quote { runs } => {
            out.push_str(r#"<w:p><w:pPr><w:pStyle w:val="Quote"/></w:pPr>"#);
            serialize_runs(runs, doc_rels, hyperlink_ids, out)?;
            out.push_str("</w:p>");
        }
        LexicalBlock::CodeBlock { code, .. } => {
            out.push_str(r#"<w:p><w:pPr><w:pStyle w:val="Code"/></w:pPr>"#);
            let lines: Vec<&str> = code.split('\n').collect();
            for (idx, line) in lines.iter().enumerate() {
                if idx > 0 {
                    out.push_str("<w:r><w:br/></w:r>");
                }
                if !line.is_empty() {
                    out.push_str(r#"<w:r><w:t xml:space="preserve">"#);
                    escape_xml(line, out);
                    out.push_str("</w:t></w:r>");
                }
            }
            out.push_str("</w:p>");
        }
        LexicalBlock::Table { rows } => {
            out.push_str("<w:tbl>");
            for row in rows {
                out.push_str("<w:tr>");
                for cell in row {
                    out.push_str("<w:tc><w:p>");
                    if !cell.is_empty() {
                        out.push_str(r#"<w:r><w:t xml:space="preserve">"#);
                        escape_xml(cell, out);
                        out.push_str("</w:t></w:r>");
                    }
                    out.push_str("</w:p></w:tc>");
                }
                out.push_str("</w:tr>");
            }
            out.push_str("</w:tbl>");
        }
        LexicalBlock::HorizontalRule => {
            out.push_str(
                r#"<w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="1" w:color="auto"/></w:pBdr></w:pPr></w:p>"#,
            );
        }
        LexicalBlock::Image { alt, .. } => {
            out.push_str("<w:p><w:r><w:t>");
            escape_xml(alt, out);
            out.push_str("</w:t></w:r></w:p>");
        }
        LexicalBlock::RawOpaque { plain_text, .. } => {
            out.push_str("<w:p>");
            if !plain_text.is_empty() {
                out.push_str(r#"<w:r><w:t xml:space="preserve">"#);
                escape_xml(plain_text, out);
                out.push_str("</w:t></w:r>");
            }
            out.push_str("</w:p>");
        }
    }
    Ok(())
}

fn serialize_runs(
    runs: &[LexicalTextRun],
    doc_rels: &mut Relationships,
    hyperlink_ids: &mut BTreeMap<String, String>,
    out: &mut String,
) -> Result<(), WordError> {
    for run in runs {
        if run.text.is_empty() {
            continue;
        }
        let link_rid = match &run.link_url {
            Some(url) if !url.is_empty() => {
                if let Some(existing) = hyperlink_ids.get(url) {
                    Some(existing.clone())
                } else {
                    let rel_id = doc_rels.add_external(
                        RelType::parse(HYPERLINK_REL_TYPE)?,
                        url.clone(),
                        None,
                    );
                    let id = rel_id.as_str().to_owned();
                    hyperlink_ids.insert(url.clone(), id.clone());
                    Some(id)
                }
            }
            _ => None,
        };
        if let Some(ref rid) = link_rid {
            out.push_str(&format!(r#"<w:hyperlink r:id="{rid}">"#));
        }
        out.push_str("<w:r>");
        if !run.format.is_empty() {
            out.push_str("<w:rPr>");
            if run.format.contains(TextFormatMask::CODE) {
                out.push_str(r#"<w:rFonts w:ascii="Courier New" w:hAnsi="Courier New"/>"#);
            }
            if run.format.contains(TextFormatMask::BOLD) {
                out.push_str("<w:b/>");
            }
            if run.format.contains(TextFormatMask::ITALIC) {
                out.push_str("<w:i/>");
            }
            if run.format.contains(TextFormatMask::STRIKETHROUGH) {
                out.push_str("<w:strike/>");
            }
            if run.format.contains(TextFormatMask::UNDERLINE) {
                out.push_str(r#"<w:u w:val="single"/>"#);
            }
            if run.format.contains(TextFormatMask::SUBSCRIPT) {
                out.push_str(r#"<w:vertAlign w:val="subscript"/>"#);
            } else if run.format.contains(TextFormatMask::SUPERSCRIPT) {
                out.push_str(r#"<w:vertAlign w:val="superscript"/>"#);
            }
            out.push_str("</w:rPr>");
        }
        let lines: Vec<&str> = run.text.split('\n').collect();
        for (idx, line) in lines.iter().enumerate() {
            if idx > 0 {
                out.push_str("<w:br/>");
            }
            if !line.is_empty() {
                out.push_str(r#"<w:t xml:space="preserve">"#);
                escape_xml(line, out);
                out.push_str("</w:t>");
            }
        }
        out.push_str("</w:r>");
        if link_rid.is_some() {
            out.push_str("</w:hyperlink>");
        }
    }
    Ok(())
}

fn escape_xml(input: &str, out: &mut String) {
    for c in input.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
}
