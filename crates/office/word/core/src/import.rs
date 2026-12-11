//! Pure, zero-I/O `.docx` → [`loro::LoroDoc`] and Markdown → [`loro::LoroDoc`] import pipelines.

use loro::{LoroDoc, LoroMap, LoroText};
use opc_core::{
    AssetStore, ContentType, OpcError, OpcPackage, PartPath, RawGuard, RelSource, RelType,
    Relationships, XmlFragment, extract_binary_part,
};

use crate::error::WordError;
use crate::lexical::{LexicalBlock, LexicalDocument, LexicalTextRun};
use crate::schema::{
    BLOCK_ORDER_CONTAINER, BLOCKS_CONTAINER, BlockSnapshot, FIELD_BLOCK_ID, FIELD_BODY_PREFIX,
    FIELD_BODY_SUFFIX, FIELD_CANONICAL_HASH, FIELD_CODE_LANGUAGE, FIELD_CONTENT_TYPE,
    FIELD_DOCUMENT_CANONICAL_HASH, FIELD_DOCUMENT_CONTENT_TYPE, FIELD_DOCUMENT_RAW, FIELD_ENTRIES,
    FIELD_HEADING_LEVEL, FIELD_IMAGE_ALT, FIELD_IMAGE_PART_PATH, FIELD_KIND, FIELD_LEADING_TRIVIA,
    FIELD_LIST_INDENT, FIELD_LIST_MARKER, FIELD_LIST_ORDERED, FIELD_MAIN_PART, FIELD_OPAQUE_TAG,
    FIELD_P_PR_TEMPLATE, FIELD_R_PR_TEMPLATE, FIELD_RAW, FIELD_RAW_XML, FIELD_REL_PREFIX,
    FIELD_SCHEMA_VERSION, FIELD_STRICT_OOXML, FIELD_TABLE_ROWS, FIELD_TEXT, FIELD_WML_PREFIX,
    KIND_CODE_BLOCK, KIND_HEADING, KIND_HORIZONTAL_RULE, KIND_LIST_ITEM, KIND_PARAGRAPH,
    KIND_QUOTE, KIND_RAW_OPAQUE, KIND_TABLE, META_CONTAINER, OPC_ASSETS_CONTAINER,
    OPC_PARTS_CONTAINER, OPC_RELS_CONTAINER, OPC_TYPES_CONTAINER, SCHEMA_VERSION,
    canonical_document_bytes, canonical_rels_bytes, configure_text_styles, loro_err,
    write_runs_to_loro_text,
};
use crate::types::{
    BlockId, DOCUMENT_CONTENT_TYPE, NUMBERING_CONTENT_TYPE, NUMBERING_REL_TYPE,
    NUMBERING_REL_TYPE_STRICT, STYLES_CONTENT_TYPE, STYLES_REL_TYPE, STYLES_REL_TYPE_STRICT,
    is_word_content_type,
};
use crate::xml_ops::{NumberingIndex, ParsedBodyBlock, StylesIndex, parse_document_body};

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

/// Imports a `.docx` OPC archive into a new [`LoroDoc`], offloading all binary media,
/// embedded fonts, and non-UTF-8 parts through `assets`.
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
    let main_ct = main_ct.expect("checked WordprocessingML content type above");

    let doc = LoroDoc::new();
    configure_text_styles(&doc);

    // 1. Store [Content_Types].xml raw UTF-8 string for lossless passthrough.
    let ct_bytes = package.read_part(&PartPath::content_types())?.into_owned();
    let ct_fragment = XmlFragment::from_utf8(ct_bytes)?;
    let types_map = doc.get_map(OPC_TYPES_CONTAINER);
    types_map
        .insert(FIELD_RAW, ct_fragment.as_str())
        .map_err(loro_err)?;

    // 2. Parse optional styles.xml and numbering.xml referenced from document.xml.rels.
    let doc_rels = package.rels_for(&RelSource::Part(main_part.clone())).ok();
    let styles_index = load_styles_index(&package, doc_rels.as_ref())?;
    let numbering_index = load_numbering_index(&package, doc_rels.as_ref())?;

    // 3. Parse document.xml body into shell + per-block snapshots with RawGuards.
    let doc_bytes = package.read_part(&main_part)?.into_owned();
    let doc_fragment = XmlFragment::from_utf8(doc_bytes)?;
    let parsed_body = parse_document_body(
        doc_fragment.as_str(),
        main_part.as_str(),
        doc_rels.as_ref(),
        styles_index.as_ref(),
        numbering_index.as_ref(),
    )?;

    let block_order = doc.get_movable_list(BLOCK_ORDER_CONTAINER);
    let blocks_map = doc.get_map(BLOCKS_CONTAINER);
    let mut snapshots = Vec::with_capacity(parsed_body.blocks.len());

    for block in &parsed_body.blocks {
        let snapshot = write_parsed_block(&blocks_map, block)?;
        block_order
            .push(block.block_id.as_str())
            .map_err(loro_err)?;
        snapshots.push(snapshot);
    }

    let doc_guard = RawGuard::new(doc_fragment, &canonical_document_bytes(&snapshots));
    let meta_map = doc.get_map(META_CONTAINER);
    meta_map
        .insert(FIELD_SCHEMA_VERSION, SCHEMA_VERSION)
        .map_err(loro_err)?;
    meta_map
        .insert(FIELD_MAIN_PART, main_part.as_str())
        .map_err(loro_err)?;
    meta_map
        .insert(FIELD_DOCUMENT_CONTENT_TYPE, main_ct.as_str())
        .map_err(loro_err)?;
    meta_map
        .insert(FIELD_DOCUMENT_RAW, doc_guard.raw().as_str())
        .map_err(loro_err)?;
    meta_map
        .insert(
            FIELD_DOCUMENT_CANONICAL_HASH,
            doc_guard.canonical_hash().as_str(),
        )
        .map_err(loro_err)?;
    meta_map
        .insert(FIELD_BODY_PREFIX, parsed_body.body_prefix.as_str())
        .map_err(loro_err)?;
    meta_map
        .insert(FIELD_BODY_SUFFIX, parsed_body.body_suffix.as_str())
        .map_err(loro_err)?;
    meta_map
        .insert(FIELD_WML_PREFIX, parsed_body.wml_prefix.as_str())
        .map_err(loro_err)?;
    meta_map
        .insert(FIELD_REL_PREFIX, parsed_body.rel_prefix.as_str())
        .map_err(loro_err)?;
    meta_map
        .insert(FIELD_STRICT_OOXML, parsed_body.strict_ooxml)
        .map_err(loro_err)?;

    // 4. Import remaining parts: .rels -> opcRels, non-media UTF-8 XML -> opcParts, binaries -> AssetStore.
    let parts_map = doc.get_map(OPC_PARTS_CONTAINER);
    let rels_map = doc.get_map(OPC_RELS_CONTAINER);
    let assets_map = doc.get_map(OPC_ASSETS_CONTAINER);
    let main_key = main_part.opc_key();

    for path in package.part_paths() {
        let key = path.opc_key();
        if path.is_content_types() || key == main_key {
            continue;
        }

        if path.is_rels_part() {
            let raw_bytes = package.read_part(path)?.into_owned();
            if let Some(source) = path.rels_source()
                && let Ok(fragment) = XmlFragment::from_utf8(raw_bytes.clone())
            {
                let parsed_rels = Relationships::parse(source, &raw_bytes)?;
                let rel_vec: Vec<opc_core::Relationship> = parsed_rels.iter().cloned().collect();
                let rels_guard = RawGuard::new(fragment, &canonical_rels_bytes(&rel_vec));

                let entry = rels_map
                    .insert_container(path.as_str(), LoroMap::new())
                    .map_err(loro_err)?;
                entry
                    .insert(FIELD_RAW, rels_guard.raw().as_str())
                    .map_err(loro_err)?;
                entry
                    .insert(FIELD_CANONICAL_HASH, rels_guard.canonical_hash().as_str())
                    .map_err(loro_err)?;
                let entries_map = entry
                    .insert_container(FIELD_ENTRIES, LoroMap::new())
                    .map_err(loro_err)?;
                for rel in &rel_vec {
                    let json = serde_json::to_string(rel)
                        .map_err(|err| WordError::CorruptState(err.to_string()))?;
                    entries_map
                        .insert(rel.id.as_str(), json.as_str())
                        .map_err(loro_err)?;
                }
                continue;
            }
        }

        let ct = package
            .content_type_of(path)
            .ok_or_else(|| OpcError::MissingContentType(path.clone()))?;

        if is_inline_xml_part(path, ct) {
            let raw_bytes = package.read_part(path)?.into_owned();
            if let Ok(fragment) = XmlFragment::from_utf8(raw_bytes) {
                let entry = parts_map
                    .insert_container(path.as_str(), LoroMap::new())
                    .map_err(loro_err)?;
                entry
                    .insert(FIELD_RAW, fragment.as_str())
                    .map_err(loro_err)?;
                entry
                    .insert(FIELD_CONTENT_TYPE, ct.as_str())
                    .map_err(loro_err)?;
                continue;
            }
        }

        // Binary media, embedded fonts, OLE embeddings, or non-UTF-8 parts: offload to AssetStore.
        let desc = extract_binary_part(&package, path, assets)?;
        let desc_json =
            serde_json::to_string(&desc).map_err(|err| WordError::CorruptState(err.to_string()))?;
        assets_map
            .insert(path.as_str(), desc_json.as_str())
            .map_err(loro_err)?;
    }

    doc.commit();
    Ok(doc)
}

/// Creates a valid `.docx`-exportable [`LoroDoc`] directly from CommonMark / GFM Markdown
/// through the unified [`LexicalDocument`] model.
pub fn import_markdown(md: &str) -> Result<LoroDoc, WordError> {
    let lexical = LexicalDocument::from_markdown(md);
    let doc = LoroDoc::new();
    configure_text_styles(&doc);

    let main_part = PartPath::parse("/word/document.xml")?;
    let styles_part = PartPath::parse("/word/styles.xml")?;
    let numbering_part = PartPath::parse("/word/numbering.xml")?;
    let main_ct = ContentType::parse(DOCUMENT_CONTENT_TYPE)?;
    let styles_ct = ContentType::parse(STYLES_CONTENT_TYPE)?;
    let numbering_ct = ContentType::parse(NUMBERING_CONTENT_TYPE)?;

    // Build minimal valid [Content_Types].xml, /_rels/.rels, and /word/_rels/document.xml.rels.
    let mut scaffold = OpcPackage::new();
    scaffold.write_part(
        main_part.clone(),
        format!("{MARKDOWN_DOCUMENT_PREFIX}{MARKDOWN_DOCUMENT_SUFFIX}").into_bytes(),
        Some(main_ct.clone()),
    )?;
    scaffold.write_part(
        styles_part.clone(),
        MARKDOWN_STYLES_XML.as_bytes().to_vec(),
        Some(styles_ct.clone()),
    )?;
    scaffold.write_part(
        numbering_part.clone(),
        MARKDOWN_NUMBERING_XML.as_bytes().to_vec(),
        Some(numbering_ct.clone()),
    )?;

    let mut pkg_rels = Relationships::empty(RelSource::Package);
    pkg_rels.add_internal(RelType::office_document(), &main_part, None);
    scaffold.set_rels(&pkg_rels);

    let mut doc_rels = Relationships::empty(RelSource::Part(main_part.clone()));
    doc_rels.add_internal(RelType::parse(STYLES_REL_TYPE)?, &styles_part, None);
    doc_rels.add_internal(RelType::parse(NUMBERING_REL_TYPE)?, &numbering_part, None);
    scaffold.set_rels(&doc_rels);

    let ct_fragment = XmlFragment::from_utf8(scaffold.content_types().to_bytes())?;
    let types_map = doc.get_map(OPC_TYPES_CONTAINER);
    types_map
        .insert(FIELD_RAW, ct_fragment.as_str())
        .map_err(loro_err)?;

    let meta_map = doc.get_map(META_CONTAINER);
    meta_map
        .insert(FIELD_SCHEMA_VERSION, SCHEMA_VERSION)
        .map_err(loro_err)?;
    meta_map
        .insert(FIELD_MAIN_PART, main_part.as_str())
        .map_err(loro_err)?;
    meta_map
        .insert(FIELD_DOCUMENT_CONTENT_TYPE, main_ct.as_str())
        .map_err(loro_err)?;
    meta_map
        .insert(FIELD_BODY_PREFIX, MARKDOWN_DOCUMENT_PREFIX)
        .map_err(loro_err)?;
    meta_map
        .insert(FIELD_BODY_SUFFIX, MARKDOWN_DOCUMENT_SUFFIX)
        .map_err(loro_err)?;
    meta_map.insert(FIELD_WML_PREFIX, "w").map_err(loro_err)?;
    meta_map.insert(FIELD_REL_PREFIX, "r").map_err(loro_err)?;
    meta_map
        .insert(FIELD_STRICT_OOXML, false)
        .map_err(loro_err)?;

    let parts_map = doc.get_map(OPC_PARTS_CONTAINER);
    for (part_path, xml, ct) in [
        (&styles_part, MARKDOWN_STYLES_XML, &styles_ct),
        (&numbering_part, MARKDOWN_NUMBERING_XML, &numbering_ct),
    ] {
        let entry = parts_map
            .insert_container(part_path.as_str(), LoroMap::new())
            .map_err(loro_err)?;
        entry.insert(FIELD_RAW, xml).map_err(loro_err)?;
        entry
            .insert(FIELD_CONTENT_TYPE, ct.as_str())
            .map_err(loro_err)?;
    }

    let rels_map = doc.get_map(OPC_RELS_CONTAINER);
    for rels in [&pkg_rels, &doc_rels] {
        let rels_path = rels.source().rels_part_path();
        let rel_vec: Vec<opc_core::Relationship> = rels.iter().cloned().collect();
        let entry = rels_map
            .insert_container(rels_path.as_str(), LoroMap::new())
            .map_err(loro_err)?;
        let entries_map = entry
            .insert_container(FIELD_ENTRIES, LoroMap::new())
            .map_err(loro_err)?;
        for rel in &rel_vec {
            let json = serde_json::to_string(rel)
                .map_err(|err| WordError::CorruptState(err.to_string()))?;
            entries_map
                .insert(rel.id.as_str(), json.as_str())
                .map_err(loro_err)?;
        }
    }

    let block_order = doc.get_movable_list(BLOCK_ORDER_CONTAINER);
    let blocks_map = doc.get_map(BLOCKS_CONTAINER);

    for (idx, block) in lexical.blocks.iter().enumerate() {
        let block_id = BlockId::parse(&format!("b{}", idx + 1))?;
        write_lexical_block(&blocks_map, &block_id, block)?;
        block_order.push(block_id.as_str()).map_err(loro_err)?;
    }

    doc.commit();
    Ok(doc)
}

fn write_parsed_block(
    blocks_map: &LoroMap,
    block: &ParsedBodyBlock,
) -> Result<BlockSnapshot, WordError> {
    let entry = blocks_map
        .insert_container(block.block_id.as_str(), LoroMap::new())
        .map_err(loro_err)?;
    entry
        .insert(FIELD_BLOCK_ID, block.block_id.as_str())
        .map_err(loro_err)?;
    entry
        .insert(FIELD_KIND, block.kind.as_str())
        .map_err(loro_err)?;

    if let Some(level) = block.heading_level {
        entry
            .insert(FIELD_HEADING_LEVEL, i64::from(level.get()))
            .map_err(loro_err)?;
    }
    if block.kind == KIND_LIST_ITEM {
        entry
            .insert(FIELD_LIST_ORDERED, block.list_ordered)
            .map_err(loro_err)?;
        entry
            .insert(FIELD_LIST_INDENT, i64::from(block.list_indent))
            .map_err(loro_err)?;
        entry
            .insert(FIELD_LIST_MARKER, block.list_marker.as_str())
            .map_err(loro_err)?;
    }
    if let Some(ref lang) = block.code_language {
        entry
            .insert(FIELD_CODE_LANGUAGE, lang.as_str())
            .map_err(loro_err)?;
    }
    if !block.table_rows.is_empty() || block.kind == KIND_TABLE {
        let json = serde_json::to_string(&block.table_rows)
            .map_err(|err| WordError::CorruptState(err.to_string()))?;
        entry
            .insert(FIELD_TABLE_ROWS, json.as_str())
            .map_err(loro_err)?;
    }
    if let Some(ref img_path) = block.image_part_path {
        entry
            .insert(FIELD_IMAGE_PART_PATH, img_path.as_str())
            .map_err(loro_err)?;
    }
    if !block.image_alt.is_empty() {
        entry
            .insert(FIELD_IMAGE_ALT, block.image_alt.as_str())
            .map_err(loro_err)?;
    }
    if !block.opaque_tag.is_empty() {
        entry
            .insert(FIELD_OPAQUE_TAG, block.opaque_tag.as_str())
            .map_err(loro_err)?;
    }
    if !block.leading_trivia.is_empty() {
        entry
            .insert(FIELD_LEADING_TRIVIA, block.leading_trivia.as_str())
            .map_err(loro_err)?;
    }
    if let Some(ref p_pr) = block.p_pr_template {
        entry
            .insert(FIELD_P_PR_TEMPLATE, p_pr.as_str())
            .map_err(loro_err)?;
    }
    if let Some(ref r_pr) = block.r_pr_template {
        entry
            .insert(FIELD_R_PR_TEMPLATE, r_pr.as_str())
            .map_err(loro_err)?;
    }

    let text_container = entry
        .insert_container(FIELD_TEXT, LoroText::new())
        .map_err(loro_err)?;
    write_runs_to_loro_text(&text_container, &block.runs)?;

    // Read back normalized runs from LoroText so the RawGuard canonical hash matches export reads exactly.
    let snapshot = crate::schema::read_block_snapshot(&block.block_id, &entry)?;
    let guard = RawGuard::new(block.raw_xml.clone(), &snapshot.canonical_bytes());
    entry
        .insert(FIELD_RAW_XML, guard.raw().as_str())
        .map_err(loro_err)?;
    entry
        .insert(FIELD_CANONICAL_HASH, guard.canonical_hash().as_str())
        .map_err(loro_err)?;

    Ok(snapshot)
}

fn write_lexical_block(
    blocks_map: &LoroMap,
    block_id: &BlockId,
    block: &LexicalBlock,
) -> Result<(), WordError> {
    let entry = blocks_map
        .insert_container(block_id.as_str(), LoroMap::new())
        .map_err(loro_err)?;
    entry
        .insert(FIELD_BLOCK_ID, block_id.as_str())
        .map_err(loro_err)?;
    let text_container = entry
        .insert_container(FIELD_TEXT, LoroText::new())
        .map_err(loro_err)?;

    match block {
        LexicalBlock::Paragraph { runs } => {
            entry.insert(FIELD_KIND, KIND_PARAGRAPH).map_err(loro_err)?;
            write_runs_to_loro_text(&text_container, runs)?;
        }
        LexicalBlock::Heading { level, runs } => {
            entry.insert(FIELD_KIND, KIND_HEADING).map_err(loro_err)?;
            entry
                .insert(FIELD_HEADING_LEVEL, i64::from(level.get()))
                .map_err(loro_err)?;
            write_runs_to_loro_text(&text_container, runs)?;
        }
        LexicalBlock::ListItem {
            ordered,
            indent,
            marker,
            runs,
        } => {
            entry.insert(FIELD_KIND, KIND_LIST_ITEM).map_err(loro_err)?;
            entry
                .insert(FIELD_LIST_ORDERED, *ordered)
                .map_err(loro_err)?;
            entry
                .insert(FIELD_LIST_INDENT, i64::from(*indent))
                .map_err(loro_err)?;
            entry
                .insert(FIELD_LIST_MARKER, marker.as_str())
                .map_err(loro_err)?;
            write_runs_to_loro_text(&text_container, runs)?;
        }
        LexicalBlock::Quote { runs } => {
            entry.insert(FIELD_KIND, KIND_QUOTE).map_err(loro_err)?;
            write_runs_to_loro_text(&text_container, runs)?;
        }
        LexicalBlock::CodeBlock { language, code } => {
            entry
                .insert(FIELD_KIND, KIND_CODE_BLOCK)
                .map_err(loro_err)?;
            if let Some(lang) = language {
                entry
                    .insert(FIELD_CODE_LANGUAGE, lang.as_str())
                    .map_err(loro_err)?;
            }
            if !code.is_empty() {
                text_container.insert(0, code).map_err(loro_err)?;
            }
        }
        LexicalBlock::Table { rows } => {
            entry.insert(FIELD_KIND, KIND_TABLE).map_err(loro_err)?;
            let json = serde_json::to_string(rows)
                .map_err(|err| WordError::CorruptState(err.to_string()))?;
            entry
                .insert(FIELD_TABLE_ROWS, json.as_str())
                .map_err(loro_err)?;
        }
        LexicalBlock::HorizontalRule => {
            entry
                .insert(FIELD_KIND, KIND_HORIZONTAL_RULE)
                .map_err(loro_err)?;
        }
        LexicalBlock::Image { alt, .. } => {
            entry.insert(FIELD_KIND, KIND_PARAGRAPH).map_err(loro_err)?;
            if !alt.is_empty() {
                write_runs_to_loro_text(&text_container, &[LexicalTextRun::plain(alt.clone())])?;
            }
        }
        LexicalBlock::RawOpaque { tag, plain_text } => {
            entry
                .insert(FIELD_KIND, KIND_RAW_OPAQUE)
                .map_err(loro_err)?;
            entry
                .insert(FIELD_OPAQUE_TAG, tag.as_str())
                .map_err(loro_err)?;
            if !plain_text.is_empty() {
                text_container.insert(0, plain_text).map_err(loro_err)?;
            }
        }
    }

    Ok(())
}

fn load_styles_index(
    package: &OpcPackage,
    rels: Option<&Relationships>,
) -> Result<Option<StylesIndex>, WordError> {
    let target = rels.and_then(|r| {
        r.iter()
            .find(|rel| {
                rel.rel_type.as_str() == STYLES_REL_TYPE
                    || rel.rel_type.as_str() == STYLES_REL_TYPE_STRICT
            })
            .and_then(|rel| r.target_part(&rel.id).ok().flatten())
    });
    let Some(path) = target else {
        return Ok(None);
    };
    let Ok(bytes) = package.read_part(&path) else {
        return Ok(None);
    };
    let Ok(xml) = std::str::from_utf8(bytes.as_ref()) else {
        return Ok(None);
    };
    Ok(Some(StylesIndex::parse(xml, path.as_str())?))
}

fn load_numbering_index(
    package: &OpcPackage,
    rels: Option<&Relationships>,
) -> Result<Option<NumberingIndex>, WordError> {
    let target = rels.and_then(|r| {
        r.iter()
            .find(|rel| {
                rel.rel_type.as_str() == NUMBERING_REL_TYPE
                    || rel.rel_type.as_str() == NUMBERING_REL_TYPE_STRICT
            })
            .and_then(|rel| r.target_part(&rel.id).ok().flatten())
    });
    let Some(path) = target else {
        return Ok(None);
    };
    let Ok(bytes) = package.read_part(&path) else {
        return Ok(None);
    };
    let Ok(xml) = std::str::from_utf8(bytes.as_ref()) else {
        return Ok(None);
    };
    Ok(Some(NumberingIndex::parse(xml, path.as_str())?))
}

/// Returns `true` for non-media OOXML XML parts stored as UTF-8 text in Loro.
///
/// Media (`image/*`, `audio/*`, `video/*`, `font/*`, `/word/media/*`, `/word/fonts/*`,
/// `/word/embeddings/*`, `/word/activeX/*`) always return `false` so even SVG images or
/// embedded binaries are offloaded through [`AssetStore`] rather than inlined in Loro.
fn is_inline_xml_part(path: &PartPath, ct: &ContentType) -> bool {
    let lower_path = path.opc_key();
    if lower_path.starts_with("/word/media/")
        || lower_path.starts_with("/word/fonts/")
        || lower_path.starts_with("/word/embeddings/")
        || lower_path.starts_with("/word/activex/")
    {
        return false;
    }

    let media = ct.media_type().to_ascii_lowercase();
    if media.starts_with("image/")
        || media.starts_with("audio/")
        || media.starts_with("video/")
        || media.starts_with("font/")
        || media.contains("font")
    {
        return false;
    }

    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("xml") || ext.eq_ignore_ascii_case("vml"))
    {
        return true;
    }

    media.ends_with("+xml") || media == "application/xml" || media == "text/xml"
}
