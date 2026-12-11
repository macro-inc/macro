//! Planning: My Drive's inventory as ledger rows with typed losses.

use super::*;
use crate::ports::RunAttempt;

impl<R, S, C, W, N> ImportServiceImpl<R, S, C, W, N>
where
    R: ImportRepo + CanonicalImportRepo + NotionPlanRepo + NotionRunRepo + WrittenObjects + Clone,
    S: McpConnectionsService,
    S::Tools: crate::service::ImportMcpTools<ImportServiceImpl<R, S, C, W, N>>,
    C: EntityCreator + WorkspaceWriter,
    W: SlackWorkspaceSource,
    N: NotionConnections,
{
    #[tracing::instrument(name = "import.drive.plan", skip_all, fields(items, rows), err)]
    pub(in crate::service) async fn plan_drive(
        &self,
        user: &MacroUserIdStr<'static>,
        control: &JobControl,
    ) -> Result<()> {
        self.check_rolled_out(user).await?;
        let drive = self.drive.clone().ok_or(NOT_AVAILABLE)?;
        // This plan: everything it writes to the run and the ledger (its
        // start, scan progress, renewals, staging and totals) is fenced on
        // the attempt holding the run (`RunLease::attempt`) and, past its
        // start, on the run still being marked with this plan.
        let held = control.lease();
        let attempt = RunAttempt(held.attempt);
        let plan = Uuid::now_v7();
        if !self
            .repo
            .begin_plan_summary(user, self.workspace_source, held, plan)
            .await?
        {
            control.superseded();
            return Ok(());
        }
        let (counts, scanned) = tokio::sync::watch::channel(ScanCounts::default());
        let job = control.job_id();
        let walk = async {
            let found = drive
                .reader
                .inventory(user, &job, &|read| {
                    counts.send_replace(ScanCounts {
                        pages: u32::try_from(read.items).unwrap_or(u32::MAX),
                        data_sources: 0,
                    });
                })
                .await;
            drop(counts);
            found
        };
        let (found, ()) = tokio::join!(
            walk,
            super::super::workspace::scan::record_scan(
                &self.repo,
                user,
                scanned,
                self.workspace_source,
                Some(attempt),
            )
        );
        let found = found?;
        if control.reason().is_some() {
            return Ok(());
        }
        let rows = rows(&found, drive.writer.as_ref())?;
        let span = tracing::Span::current();
        span.record("items", found.items.len());
        span.record("rows", rows.len());
        // Renewed and staged only while this plan still is the run's, each
        // under the run's row lock (taken before any ledger row): a plan
        // another plan replaced, or whose run another attempt adopted, never
        // renews or overwrites the newer plan's rows.
        let staged = async {
            super::super::lifecycle::prepare_replace(
                &self.repo,
                self.creator.as_ref(),
                user,
                self.workspace_source,
                &rows,
                Some(attempt),
            )
            .await?;
            self.repo
                .replace_drive_plan(user, self.workspace_source, plan, attempt, &rows)
                .await
        }
        .instrument(tracing::info_span!("import.drive.plan.stage"))
        .await;
        match staged {
            Ok(Some(_)) => {}
            Ok(None) | Err(ImportError::Superseded) => {
                control.superseded();
                return Ok(());
            }
            Err(error) => return Err(error),
        }
        // Items of this Drive still in Macro: staging checked each earlier
        // copy and renewed the deleted ones, so what stays imported is live.
        let listed: HashSet<&str> = found.items.iter().map(|item| item.id.as_str()).collect();
        let already = self
            .repo
            .list(user, Some(self.workspace_source), None)
            .await?
            .iter()
            .filter(|row| {
                row.user_id == user.as_ref()
                    && row.status == ImportStatus::Imported
                    && listed.contains(row.foreign_id.as_str())
            })
            .count();
        let summary = PlanSummary {
            outside_my_drive: u32::try_from(found.outside_my_drive).unwrap_or(u32::MAX),
            already_imported: u32::try_from(already).unwrap_or(u32::MAX),
        };
        // Only while this plan still is the run's: a plan cancelled and
        // replaced, or one another process took over, writes no totals.
        if !self
            .repo
            .set_inventory_summary(
                user,
                self.workspace_source,
                plan,
                attempt,
                serde_json::to_value(&summary)?,
            )
            .await?
        {
            control.superseded();
            return Ok(());
        }
        self.notify(user).await;
        Ok(())
    }
}

/// `value` as a Macro name: trimmed, cut to `limit` graphemes (what the
/// destination takes), never empty. Returns Drive's name too when it had to
/// be cut.
pub(super) fn title(value: &str, limit: usize) -> (String, Option<String>) {
    let value = value.trim();
    if value.is_empty() {
        return ("Untitled".to_owned(), None);
    }
    let cut: String = value.graphemes(true).take(limit).collect();
    let source = (cut.len() < value.len()).then(|| value.to_owned());
    (cut, source)
}

pub(super) fn date(value: Option<&str>) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(value?)
        .ok()
        .map(|date| date.with_timezone(&chrono::Utc))
}

/// The item's page in Google Drive.
pub(super) fn item_url(item: &Item) -> String {
    let id = item.id.as_str();
    match item.kind {
        ItemKind::Folder => format!("https://drive.google.com/drive/folders/{id}"),
        ItemKind::Document => format!("https://docs.google.com/document/d/{id}/edit"),
        ItemKind::Spreadsheet => format!("https://docs.google.com/spreadsheets/d/{id}/edit"),
        ItemKind::Presentation => format!("https://docs.google.com/presentation/d/{id}/edit"),
        ItemKind::Shortcut | ItemKind::OtherGoogle | ItemKind::File => {
            format!("https://drive.google.com/file/d/{id}/view")
        }
    }
}

pub(super) fn plan_item(
    decision: NotionDecision,
    reason: Option<&str>,
    path: Vec<String>,
) -> NotionPlanItem {
    NotionPlanItem {
        decision: Some(decision),
        reason: reason.map(str::to_owned),
        path,
        rows: None,
        sample_titles: Vec::new(),
        task_fields: None,
        // Imported into the user's own Macro; they share it from there.
        shared: false,
        shared_reason: None,
        shareable: false,
        already_imported: None,
        dependency_of: Vec::new(),
        inline_on: Vec::new(),
    }
}

/// What an item becomes, and why it is skipped when it is.
pub(super) fn plan_object(
    item: &Item,
    writer: &dyn DriveImportWriter,
) -> (ImportKind, DriveObject, Option<DriveLoss>) {
    let skipped = |kind, loss| (kind, DriveObject::Skipped, Some(loss));
    let file = |file_type: Option<FileType>, export: Option<ExportFormat>| match file_type {
        Some(file_type) => (
            ImportKind::DriveFile,
            DriveObject::File {
                file_type,
                export,
                // A Sheet's or deck's listed size is not its export's.
                size: if export.is_some() { None } else { item.size },
            },
            None,
        ),
        None => skipped(ImportKind::DriveFile, DriveLoss::UnsupportedFileType),
    };
    let restricted = !item.can_download;
    match item.kind {
        ItemKind::Folder => (ImportKind::DriveFolder, DriveObject::Folder, None),
        ItemKind::Document if restricted => {
            skipped(ImportKind::DriveDocument, DriveLoss::Restricted)
        }
        ItemKind::Document => (ImportKind::DriveDocument, DriveObject::Document, None),
        ItemKind::Spreadsheet | ItemKind::Presentation | ItemKind::File if restricted => {
            skipped(ImportKind::DriveFile, DriveLoss::Restricted)
        }
        ItemKind::Spreadsheet => file(
            writer.file_type(&format!("{}.xlsx", item.name)),
            Some(ExportFormat::Xlsx),
        ),
        ItemKind::Presentation => file(
            writer.file_type(&format!("{}.pptx", item.name)),
            Some(ExportFormat::Pptx),
        ),
        ItemKind::Shortcut => skipped(ImportKind::DriveFile, DriveLoss::Shortcut),
        ItemKind::OtherGoogle => skipped(ImportKind::DriveFile, DriveLoss::UnsupportedGoogleType),
        ItemKind::File => match item.size {
            None => skipped(ImportKind::DriveFile, DriveLoss::UnknownSize),
            Some(size) if size > FILE_LIMIT => skipped(ImportKind::DriveFile, DriveLoss::TooLarge),
            Some(_) => file(writer.file_type(&item.name), None),
        },
    }
}

/// What the whole inventory says, once per plan: what a Drive import never
/// brings over, and items Drive described too incompletely to plan.
pub(super) fn inventory_notices(inventory: &Inventory) -> Vec<String> {
    let mut notices = vec![NOT_IMPORTED.to_owned()];
    match inventory.warnings.len() {
        0 => {}
        1 => notices.push("An item Drive described incompletely was skipped.".to_owned()),
        skipped => notices.push(format!(
            "{skipped} items Drive described incompletely were skipped."
        )),
    }
    notices
}

/// Every planned row, parents first: a root folder for My Drive, then the
/// tree breadth first as the reader listed it. Every row carries the
/// inventory's notices; its totals go on the run once staged
/// ([`NotionRunRepo::set_inventory_summary`]).
pub(super) fn rows(inventory: &Inventory, writer: &dyn DriveImportWriter) -> Result<Vec<PlanRow>> {
    let root = inventory.root.to_string();
    let mut paths: HashMap<&str, Vec<String>> = HashMap::from([(root.as_str(), Vec::new())]);
    let mut planned: HashSet<&str> = HashSet::from([root.as_str()]);
    let notices = inventory_notices(inventory);
    let mut rows = vec![PlanRow {
        kind: ImportKind::DriveFolder,
        foreign_id: root.clone(),
        parent_foreign_id: None,
        metadata: serde_json::to_value(DriveMeta {
            warnings: notices.clone(),
            title: ROOT_TITLE.to_owned(),
            source_title: None,
            url: Some("https://drive.google.com/drive/my-drive".to_owned()),
            plan: plan_item(NotionDecision::Copy, None, Vec::new()),
            object: DriveObject::Folder,
            created: None,
            modified: None,
            losses: Vec::new(),
        })?,
    }];
    for item in &inventory.items {
        let parent = item
            .parent
            .as_ref()
            .map_or(root.as_str(), |parent| parent.as_str());
        // The reader lists parents first; an item whose folder was not
        // planned has nowhere to go and is left out.
        if !planned.contains(parent) {
            continue;
        }
        let path = paths.get(parent).cloned().unwrap_or_default();
        let (kind, object, loss) = plan_object(item, writer);
        let limit = writer.name_limit(kind == ImportKind::DriveFolder);
        let (name, source_title) = title(&item.name, limit);
        if kind == ImportKind::DriveFolder {
            let mut inner = path.clone();
            inner.push(name.clone());
            paths.insert(item.id.as_str(), inner);
            planned.insert(item.id.as_str());
        }
        let plan = match loss {
            None => plan_item(NotionDecision::Copy, None, path),
            Some(loss) => plan_item(NotionDecision::Skip, Some(skip_reason(loss)), path),
        };
        rows.push(PlanRow {
            kind,
            foreign_id: item.id.to_string(),
            parent_foreign_id: Some(parent.to_owned()),
            metadata: serde_json::to_value(DriveMeta {
                warnings: notices.clone(),
                title: name,
                source_title,
                url: Some(item_url(item)),
                plan,
                object,
                created: date(item.created.as_deref()),
                modified: date(item.modified.as_deref()),
                losses: loss.into_iter().collect(),
            })?,
        });
    }
    Ok(rows)
}

pub(super) fn skip_reason(loss: DriveLoss) -> &'static str {
    match loss {
        DriveLoss::TooLarge => "Larger than the 50 MB import limit.",
        DriveLoss::UnknownSize => "Google Drive does not say how large this file is.",
        DriveLoss::Restricted => "Its owner does not allow downloading it.",
        DriveLoss::UnsupportedFileType => "Macro cannot store this file type.",
        DriveLoss::UnsupportedGoogleType => "This Google file type has nothing to import.",
        DriveLoss::Shortcut => "A shortcut; what it points to is imported where it lives.",
    }
}

/// Markdown without the images Drive's export embeds as `data:` URIs, which
/// would make each document as large as its pictures: inline and reference
/// images whose destination is a `data:` URI, and the reference definitions
/// only those images use. Code, links (even to a `data:` definition) and
/// images hosted elsewhere stay exactly as written. The plan's notice says
/// Docs' images stay in Drive.
pub(in crate::service) fn without_embedded_images(markdown: &str) -> String {
    use pulldown_cmark::{CowStr, Event, LinkType, Options, Parser, Tag};

    let embedded = |destination: &str| destination.trim_start().starts_with("data:");
    let parser = Parser::new_ext(markdown, Options::empty()).into_offset_iter();
    let definitions: Vec<(String, std::ops::Range<usize>, bool)> = parser
        .reference_definitions()
        .iter()
        .map(|(label, definition)| {
            (
                label.to_lowercase(),
                definition.span.clone(),
                embedded(&definition.dest),
            )
        })
        .collect();
    let reference = |link_type: LinkType, id: &CowStr<'_>| {
        matches!(
            link_type,
            LinkType::Reference | LinkType::Collapsed | LinkType::Shortcut
        )
        .then(|| id.to_lowercase())
    };
    let mut cut: Vec<std::ops::Range<usize>> = Vec::new();
    let mut by_images = HashSet::new();
    let mut by_links = HashSet::new();
    for (event, range) in parser {
        match event {
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                id,
                ..
            }) if embedded(&dest_url) => {
                by_images.extend(reference(link_type, &id));
                cut.push(range);
            }
            Event::Start(Tag::Link { link_type, id, .. }) => {
                by_links.extend(reference(link_type, &id));
            }
            _ => {}
        }
    }
    for (label, span, data) in definitions {
        if data && by_images.contains(&label) && !by_links.contains(&label) {
            // The definition's line goes with it.
            let end = if markdown[span.end..].starts_with('\n') {
                span.end + 1
            } else {
                span.end
            };
            cut.push(span.start..end);
        }
    }
    cut.sort_by_key(|range| range.start);
    let mut out = String::with_capacity(markdown.len());
    let mut at = 0;
    for range in cut {
        // An image inside a removed one is already gone.
        if range.start < at {
            continue;
        }
        out.push_str(&markdown[at..range.start]);
        at = range.end;
    }
    out.push_str(&markdown[at..]);
    out
}
