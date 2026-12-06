//! The IMAP side of a synchronization pass: STATUS, SELECT and UID FETCH on one
//! verified TLS session. FETCH responses are parsed row by row with imap-proto so
//! partial rows, rows without UID and Gmail/RFC 8474 ids stay visible, and so a
//! metadata FETCH can be consumed a chunk at a time.
use super::*;
use crate::domain::sync_core::{
    self, MAX_MESSAGE_HEADER_BYTES, MailboxStatus, NativeIds, ServerCaps, ServerRow, UidRange,
};
use crate::outbound::network::ReadLimitError;
use imap_proto::{AttributeValue, MessageSection, Response, SectionPath, Status};
use std::sync::Arc;

/// Most rows a buffered FETCH may return per requested UID (repeats and unsolicited rows).
const MAX_ROWS_PER_UID: usize = 2;

enum Running {
    /// A CHANGEDSINCE FETCH whose rows are read on demand, each chunk bounded.
    Streaming { tag: imap_proto::RequestId },
    /// A full-scan window: at most `WINDOW_ROW_LIMIT` rows within one response budget.
    Window {
        tag: imap_proto::RequestId,
        headers: bool,
        rows: usize,
    },
    /// Exact UIDs, one FETCH attempt per `next_rows` call, so the caller grants and
    /// charges each one.
    Uids { queue: Vec<Attempt>, headers: bool },
}

/// One exact FETCH command.
enum Attempt {
    /// A sub-batch, or a half of one whose reply was oversized.
    Batch(Vec<Uid>),
    /// The metadata of one UID whose header reply alone was oversized.
    Metadata(Uid),
}

pub(super) struct ProtocolFolderReader {
    session: Session<Stream>,
    connector: Connector,
    login: Login,
    transfer: Arc<TransferBudget>,
    caps: ServerCaps,
    selected: Option<(String, UidValidity)>,
    running: Option<Running>,
    /// Reads still arriving then are dropped (`FetchedRows::cut`).
    deadline: Option<tokio::time::Instant>,
    /// The socket was abandoned mid-response. It is replaced by the next command,
    /// which the caller has granted, never inside the attempt that failed.
    poisoned: bool,
}

/// Why a buffered FETCH could not finish.
enum FetchFailure {
    /// One response exceeded its limit; the socket is unusable.
    Oversized,
    /// The pass deadline arrived first; the socket is unusable.
    Cut,
    Failed(Error),
}

/// How one response read ended.
enum Read<Response> {
    Response(Response),
    /// Over its response or literal limit.
    Oversized,
    /// The pass deadline arrived first.
    Cut,
}

/// Read one response within `IO_TIMEOUT` and the pass deadline. Hitting either limit
/// or the response limit poisons the socket.
async fn read_within<Response>(
    response: impl std::future::Future<Output = std::io::Result<Option<Response>>>,
    deadline: Option<tokio::time::Instant>,
    poisoned: &mut bool,
) -> Result<Read<Response>, Error> {
    let idle = tokio::time::Instant::now() + IO_TIMEOUT;
    let limit = deadline.map_or(idle, |deadline| deadline.min(idle));
    match tokio::time::timeout_at(limit, response).await {
        Err(_) => {
            *poisoned = true;
            if deadline.is_some_and(|deadline| tokio::time::Instant::now() >= deadline) {
                Ok(Read::Cut)
            } else {
                Err(Error::ConnectionTimedOut)
            }
        }
        Ok(Err(error)) if oversized(&error) => {
            *poisoned = true;
            Ok(Read::Oversized)
        }
        Ok(Err(_)) | Ok(Ok(None)) => {
            *poisoned = true;
            Err(Error::ConnectionUnavailable)
        }
        Ok(Ok(Some(response))) => Ok(Read::Response(response)),
    }
}

/// A response or an announced literal over its limit: the socket is abandoned.
fn oversized(error: &std::io::Error) -> bool {
    error
        .get_ref()
        .and_then(|error| error.downcast_ref::<ReadLimitError>())
        .is_some_and(|limit| matches!(limit, ReadLimitError::Response | ReadLimitError::Literal))
}

fn internal_date(value: &str) -> Option<chrono::DateTime<Utc>> {
    chrono::DateTime::parse_from_str(value.trim(), "%d-%b-%Y %H:%M:%S %z")
        .ok()
        .map(|date| date.with_timezone(&Utc))
}

/// One parsed FETCH row: None when the row carried no UID.
fn parse_row(attributes: &[AttributeValue<'_>]) -> (Option<ServerRow>, Option<Vec<u8>>) {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let mut uid = None;
    let mut row = ServerRow {
        uid: Uid::MIN,
        flags: None,
        modseq: None,
        labels: None,
        internal_date: None,
        size: None,
        native: NativeIds::default(),
    };
    let mut header = None;
    for attribute in attributes {
        match attribute {
            AttributeValue::Uid(value) => uid = Some(*value),
            AttributeValue::Flags(flags) => {
                row.flags = Some(flags.iter().map(|f| f.to_string()).collect())
            }
            AttributeValue::ModSeq(value) => row.modseq = ModSeq::new(*value),
            AttributeValue::GmailLabels(labels) => {
                row.labels = Some(
                    labels
                        .iter()
                        .map(|label| folder_roles::display_path(label))
                        .collect(),
                )
            }
            AttributeValue::GmailMsgId(value) => {
                row.native.message_id = Some(format!("g:{value:x}"))
            }
            AttributeValue::GmailThrId(value) => {
                row.native.thread_id = ThreadId::new(format!("g:{value:x}")).ok()
            }
            AttributeValue::EmailId(value) => {
                row.native.message_id =
                    Some(format!("o:{}", URL_SAFE_NO_PAD.encode(value.as_bytes())))
            }
            AttributeValue::ThreadId(Some(value)) => {
                row.native.thread_id =
                    ThreadId::new(format!("o:{}", URL_SAFE_NO_PAD.encode(value.as_bytes()))).ok()
            }
            AttributeValue::InternalDate(value) => row.internal_date = internal_date(value),
            AttributeValue::Rfc822Size(value) => row.size = Some(*value),
            AttributeValue::BodySection {
                section: Some(SectionPath::Full(MessageSection::Header)),
                data: Some(data),
                ..
            } => header = Some(data.to_vec()),
            _ => {}
        }
    }
    // A UID of zero is no UID: the row stays unidentified.
    (
        uid.and_then(Uid::new).map(|uid| ServerRow { uid, ..row }),
        header,
    )
}

impl ProtocolFolderReader {
    pub(super) async fn open(
        transport: &ProtocolTransport,
        c: &Credentials,
    ) -> Result<Self, Error> {
        let transfer = Arc::new(TransferBudget::new(MAX_SESSION_BYTES));
        let mut session = transport
            .imap_with_budget(&c.imap, Some(transfer.clone()))
            .await?;
        let capabilities = session
            .limit_response(ResponseLimit::Metadata)
            .capabilities()
            .await
            .map_err(|e| imap_error(e, false))?;
        let caps = ServerCaps {
            condstore: capabilities.has_str("CONDSTORE"),
            objectid: capabilities.has_str("OBJECTID"),
            gmail: capabilities.has_str("X-GM-EXT-1"),
            uidplus: capabilities.has_str("UIDPLUS"),
        };
        Ok(Self {
            session,
            connector: transport.connector.clone(),
            login: c.imap.clone(),
            transfer,
            caps,
            selected: None,
            running: None,
            deadline: None,
            poisoned: false,
        })
    }

    /// Replace a poisoned socket, reselecting the folder, before a granted command.
    async fn heal(&mut self) -> Result<(), Error> {
        if self.poisoned {
            self.reconnect().await?;
            self.poisoned = false;
        }
        Ok(())
    }

    fn fields(&self, headers: bool) -> String {
        let mut fields = String::from("UID FLAGS");
        if self.caps.condstore {
            fields.push_str(" MODSEQ");
        }
        if self.caps.gmail {
            fields.push_str(" X-GM-LABELS");
        }
        if headers {
            fields.push_str(" INTERNALDATE RFC822.SIZE");
            if self.caps.gmail {
                fields.push_str(" X-GM-MSGID X-GM-THRID");
            }
            if self.caps.objectid {
                fields.push_str(" EMAILID THREADID");
            }
            fields.push_str(" BODY.PEEK[HEADER]");
        }
        fields
    }

    /// A poisoned socket is replaced, the folder selected again and its epoch checked.
    async fn reconnect(&mut self) -> Result<(), Error> {
        let (path, epoch) = self.selected.clone().ok_or(Error::ConnectionUnavailable)?;
        self.session = ProtocolTransport::open_session(
            &self.connector,
            &self.login,
            Some(self.transfer.clone()),
        )
        .await?;
        let selected = self.select_inner(&path).await?.ok_or(Error::Conflict)?;
        if selected.uid_validity != Some(epoch) {
            return Err(Error::Conflict);
        }
        Ok(())
    }

    async fn select_inner(&mut self, path: &str) -> Result<Option<MailboxStatus>, Error> {
        let session = self.session.limit_response(ResponseLimit::Metadata);
        let selected = if self.caps.condstore {
            session.select_condstore(path).await
        } else {
            session.select(path).await
        };
        match selected {
            Ok(mailbox) => Ok(Some(MailboxStatus {
                uid_validity: mailbox.uid_validity.and_then(UidValidity::new),
                uid_next: mailbox.uid_next.and_then(UidNext::new),
                messages: mailbox.exists,
                highest_modseq: mailbox
                    .highest_modseq
                    .and_then(ModSeq::new)
                    .filter(|_| self.caps.condstore),
            })),
            Err(async_imap::error::Error::No(_)) => Ok(None),
            Err(error) => Err(imap_error(error, false)),
        }
    }

    /// Run one FETCH to completion, at most `max_rows` rows.
    async fn collect(
        &mut self,
        set: &str,
        fields: &str,
        limit: ResponseLimit,
        max_rows: usize,
    ) -> Result<FetchedRows, FetchFailure> {
        // `set` is built only from typed u32 values.
        let tag = self
            .session
            .limit_response(limit)
            .run_command(format!("UID FETCH {set} ({fields})"))
            .await
            .map_err(|e| FetchFailure::Failed(imap_error(e, false)))?;
        let mut rows = FetchedRows::default();
        loop {
            let response = match read_within(
                self.session.read_response(),
                self.deadline,
                &mut self.poisoned,
            )
            .await
            .map_err(FetchFailure::Failed)?
            {
                Read::Response(response) => response,
                Read::Oversized => return Err(FetchFailure::Oversized),
                Read::Cut => return Err(FetchFailure::Cut),
            };
            match response.parsed() {
                Response::Fetch(_, attributes) => {
                    if rows.page.rows.len()
                        + usize::try_from(rows.page.unidentified).unwrap_or(usize::MAX)
                        >= max_rows
                    {
                        return Err(FetchFailure::Failed(Error::Throttled));
                    }
                    let (row, header) = parse_row(attributes);
                    match row {
                        Some(row) => {
                            if let Some(header) = header {
                                rows.headers.insert(row.uid, header);
                            }
                            rows.page.rows.push(row);
                        }
                        None => rows.page.unidentified += 1,
                    }
                }
                Response::Done {
                    tag: done, status, ..
                } if *done == tag => {
                    return if *status == Status::Ok {
                        Ok(rows)
                    } else {
                        Err(FetchFailure::Failed(Error::ConnectionUnavailable))
                    };
                }
                _ => {}
            }
        }
    }

    /// One exact FETCH attempt. A response or literal over its limit poisons the
    /// socket and queues the attempt's halves, or a lone UID's metadata, each a
    /// separate attempt; the socket is replaced only by the next attempt.
    async fn attempt(
        &mut self,
        attempt: Attempt,
        headers: bool,
        queue: &mut Vec<Attempt>,
    ) -> Result<FetchedRows, Error> {
        let (batch, headers, metadata_of) = match attempt {
            Attempt::Batch(batch) => (batch, headers, None),
            Attempt::Metadata(uid) => (vec![uid], false, Some(uid)),
        };
        let fields = self.fields(headers);
        let set = batch
            .iter()
            .map(Uid::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let limit = if headers {
            ResponseLimit::Headers
        } else {
            ResponseLimit::Metadata
        };
        match self
            .collect(&set, &fields, limit, batch.len() * MAX_ROWS_PER_UID)
            .await
        {
            Ok(mut rows) => {
                let large = rows
                    .headers
                    .iter()
                    .filter(|(_, header)| header.len() > MAX_MESSAGE_HEADER_BYTES)
                    .map(|(uid, _)| *uid)
                    .collect::<Vec<_>>();
                for uid in large {
                    rows.headers.remove(&uid);
                    rows.oversized.push(uid);
                }
                rows.oversized.extend(metadata_of);
                Ok(rows)
            }
            Err(FetchFailure::Oversized) if metadata_of.is_some() => Err(Error::Throttled),
            Err(FetchFailure::Oversized) => {
                if let [uid] = batch[..] {
                    queue.push(Attempt::Metadata(uid));
                } else {
                    let (first, second) = batch.split_at(batch.len() / 2);
                    queue.push(Attempt::Batch(second.to_vec()));
                    queue.push(Attempt::Batch(first.to_vec()));
                }
                Ok(FetchedRows::default())
            }
            Err(FetchFailure::Cut) => Ok(FetchedRows {
                cut: true,
                ..FetchedRows::default()
            }),
            Err(FetchFailure::Failed(error)) => Err(error),
        }
    }
}

impl ProtocolFolderReader {
    /// Read one chunk of a window FETCH. Past `WINDOW_ROW_LIMIT` rows, or past the
    /// window's response or literal limit, the FETCH is abandoned and the chunk
    /// marked `overflow`; at the pass deadline it is marked `cut`. Either way the
    /// socket is replaced (epoch-checked) by the next command.
    async fn read_window(
        &mut self,
        tag: imap_proto::RequestId,
        headers: bool,
        mut total: usize,
        max: usize,
    ) -> Result<Option<FetchedRows>, Error> {
        let mut rows = FetchedRows::default();
        loop {
            let response = match read_within(
                self.session.read_response(),
                self.deadline,
                &mut self.poisoned,
            )
            .await?
            {
                Read::Response(response) => response,
                Read::Oversized => {
                    rows.overflow = true;
                    return Ok(Some(rows));
                }
                Read::Cut => {
                    rows.cut = true;
                    return Ok(Some(rows));
                }
            };
            match response.parsed() {
                Response::Fetch(_, attributes) => {
                    total += 1;
                    if total > sync_core::WINDOW_ROW_LIMIT {
                        // Abandoned: the next granted command replaces the socket.
                        self.poisoned = true;
                        rows.overflow = true;
                        return Ok(Some(rows));
                    }
                    let (row, header) = parse_row(attributes);
                    match row {
                        Some(row) => {
                            match header {
                                Some(header) if header.len() > MAX_MESSAGE_HEADER_BYTES => {
                                    rows.oversized.push(row.uid)
                                }
                                Some(header) => {
                                    rows.headers.insert(row.uid, header);
                                }
                                None => {}
                            }
                            rows.page.rows.push(row);
                        }
                        None => rows.page.unidentified += 1,
                    }
                    let read = rows.page.rows.len()
                        + usize::try_from(rows.page.unidentified).unwrap_or(usize::MAX);
                    if read >= max {
                        self.running = Some(Running::Window {
                            tag,
                            headers,
                            rows: total,
                        });
                        return Ok(Some(rows));
                    }
                }
                Response::Done {
                    tag: done, status, ..
                } if *done == tag => {
                    if *status != Status::Ok {
                        return Err(Error::ConnectionUnavailable);
                    }
                    let empty = rows.page.rows.is_empty() && rows.page.unidentified == 0;
                    return Ok((!empty).then_some(rows));
                }
                _ => {}
            }
        }
    }
}

#[async_trait::async_trait]
impl FolderReader for ProtocolFolderReader {
    fn caps(&self) -> ServerCaps {
        self.caps
    }

    async fn catalog(
        &mut self,
        preferences: &crate::domain::account_settings::FolderPreferences,
    ) -> Result<Vec<CatalogFolder>, Error> {
        let mut catalog = ProtocolTransport::list_folders(&mut self.session).await?;
        let gmail_plan = if self.caps.gmail {
            let paths = gmail::special_paths(&mut self.session).await?;
            paths
                .all
                .map(|all| gmail::Plan::new(&catalog, all, paths.starred.as_deref()))
        } else {
            None
        };
        if let Some(plan) = &gmail_plan {
            for (folder, path) in &mut catalog {
                if plan.is_all(path) {
                    folder.role = FolderRole::Archive;
                }
            }
        }
        let selected = folder_roles::monitored_ids(&catalog, preferences);
        let mut result = Vec::with_capacity(catalog.len());
        for (mut folder, path) in catalog {
            let detected_role = Some(folder.role);
            folder.role = preferences.role(&folder);
            let virtual_label = gmail_plan
                .as_ref()
                .and_then(|p| p.label(folder.id.as_str()));
            let is_all = gmail_plan.as_ref().is_some_and(|p| p.is_all(&path));
            let gmail_physical = gmail_plan
                .as_ref()
                .is_some_and(|p| p.physical(folder.id.as_str()));
            let syncs = preferences.syncs(folder.id.as_str());
            folder.sync_enabled =
                syncs && selected.contains(&folder.id) && folder.role != FolderRole::Drafts;
            let physical = !((!syncs && !is_all)
                || folder.role == FolderRole::Drafts
                || (gmail_plan.is_some() && !gmail_physical)
                || (!selected.contains(&folder.id) && !gmail_physical));
            let mut path = path;
            if let (Some(plan), Some(label)) = (&gmail_plan, &virtual_label) {
                if label == "\\All" && !syncs {
                    folder.sync_enabled = false;
                }
                if !gmail_physical && syncs && selected.contains(&folder.id) && label != "\\Drafts"
                {
                    // A label feed reads All Mail's UIDs.
                    path = plan.all_path().to_owned();
                    folder.sync_enabled = true;
                }
            }
            result.push(CatalogFolder {
                folder,
                path,
                detected_role,
                virtual_label,
                physical,
            });
        }
        Ok(result)
    }

    async fn status(&mut self, path: &str) -> Result<Option<MailboxStatus>, Error> {
        self.heal().await?;
        let items = if self.caps.condstore {
            "(UIDVALIDITY UIDNEXT MESSAGES HIGHESTMODSEQ)"
        } else {
            "(UIDVALIDITY UIDNEXT MESSAGES)"
        };
        match self
            .session
            .limit_response(ResponseLimit::Metadata)
            .status(path, items)
            .await
        {
            Ok(mailbox) => Ok(Some(MailboxStatus {
                uid_validity: mailbox.uid_validity.and_then(UidValidity::new),
                uid_next: mailbox.uid_next.and_then(UidNext::new),
                messages: mailbox.exists,
                highest_modseq: mailbox
                    .highest_modseq
                    .and_then(ModSeq::new)
                    .filter(|_| self.caps.condstore),
            })),
            Err(async_imap::error::Error::No(_)) => Ok(None),
            Err(error) => Err(imap_error(error, false)),
        }
    }

    async fn select(&mut self, path: &str) -> Result<Option<MailboxStatus>, Error> {
        if self.running.is_some() {
            return Err(Error::Invalid);
        }
        self.heal().await?;
        let status = self.select_inner(path).await?;
        self.selected = status
            .and_then(|s| s.uid_validity)
            .map(|epoch| (path.to_owned(), epoch));
        Ok(status)
    }

    async fn fetch(
        &mut self,
        set: FetchSet,
        items: FetchItems,
        changed_since: Option<ModSeq>,
    ) -> Result<(), Error> {
        if self.running.is_some() || self.selected.is_none() {
            return Err(Error::Invalid);
        }
        let modifier = changed_since
            .map(|modseq| format!(" (CHANGEDSINCE {modseq})"))
            .unwrap_or_default();
        match set {
            FetchSet::Uids(uids) => {
                // Pop order: the first sub-batch is fetched first.
                let mut queue = uids
                    .chunks(sync_core::HEADER_BATCH_MAX)
                    .map(|chunk| Attempt::Batch(chunk.to_vec()))
                    .collect::<Vec<_>>();
                queue.reverse();
                self.running = Some(Running::Uids {
                    queue,
                    headers: items.headers,
                });
            }
            FetchSet::Window(UidRange { first, last }) => {
                self.heal().await?;
                let fields = self.fields(items.headers);
                let limit = if items.headers {
                    ResponseLimit::Headers
                } else {
                    ResponseLimit::Metadata
                };
                // One response budget for the whole window, not per chunk.
                let tag = self
                    .session
                    .limit_response(limit)
                    .run_command(format!("UID FETCH {first}:{last} ({fields}){modifier}"))
                    .await
                    .map_err(|e| imap_error(e, false))?;
                self.running = Some(Running::Window {
                    tag,
                    headers: items.headers,
                    rows: 0,
                });
            }
            FetchSet::Stream(UidRange { first, last }) => {
                self.heal().await?;
                let fields = self.fields(false);
                let tag = self
                    .session
                    .limit_response(ResponseLimit::Metadata)
                    .run_command(format!("UID FETCH {first}:{last} ({fields}){modifier}"))
                    .await
                    .map_err(|e| imap_error(e, false))?;
                self.running = Some(Running::Streaming { tag });
            }
        }
        Ok(())
    }

    async fn next_rows(&mut self, max: usize) -> Result<Option<FetchedRows>, Error> {
        match self.running.take() {
            None => Ok(None),
            Some(Running::Uids { mut queue, headers }) => {
                // One attempt per call, so the caller grants and charges each.
                let Some(attempt) = queue.pop() else {
                    return Ok(None);
                };
                self.heal().await?;
                let mut rows = self.attempt(attempt, headers, &mut queue).await?;
                rows.attempt_done = true;
                rows.more_attempts = !queue.is_empty() && !rows.cut;
                if rows.more_attempts {
                    self.running = Some(Running::Uids { queue, headers });
                }
                Ok(Some(rows))
            }
            Some(Running::Window { tag, headers, rows }) => {
                self.read_window(tag, headers, rows, max).await
            }
            Some(Running::Streaming { tag }) => {
                // Each chunk is bounded on its own; the FETCH as a whole may be large.
                self.session
                    .get_mut()
                    .begin_response(ResponseLimit::Metadata);
                let mut rows = FetchedRows::default();
                loop {
                    let response = match read_within(
                        self.session.read_response(),
                        self.deadline,
                        &mut self.poisoned,
                    )
                    .await?
                    {
                        Read::Response(response) => response,
                        Read::Oversized => return Err(Error::ConnectionUnavailable),
                        Read::Cut => {
                            rows.cut = true;
                            return Ok(Some(rows));
                        }
                    };
                    match response.parsed() {
                        Response::Fetch(_, attributes) => {
                            match parse_row(attributes).0 {
                                Some(row) => rows.page.rows.push(row),
                                None => rows.page.unidentified += 1,
                            }
                            let read = rows.page.rows.len()
                                + usize::try_from(rows.page.unidentified).unwrap_or(usize::MAX);
                            if read >= max {
                                self.running = Some(Running::Streaming { tag });
                                return Ok(Some(rows));
                            }
                        }
                        Response::Done {
                            tag: done, status, ..
                        } if *done == tag => {
                            if *status != Status::Ok {
                                return Err(Error::ConnectionUnavailable);
                            }
                            let empty = rows.page.rows.is_empty() && rows.page.unidentified == 0;
                            return Ok((!empty).then_some(rows));
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    async fn abandon(&mut self) -> Result<(), Error> {
        match self.running.take() {
            // Exact UIDs run one complete FETCH per chunk: nothing is in flight.
            None | Some(Running::Uids { .. }) => {}
            // The next command replaces the socket.
            Some(Running::Window { .. } | Running::Streaming { .. }) => self.poisoned = true,
        }
        Ok(())
    }

    fn set_deadline(&mut self, deadline: tokio::time::Instant) {
        self.deadline = Some(deadline);
    }

    fn transfer_left(&self) -> usize {
        self.transfer.left()
    }

    fn response_limit(&self, headers: bool) -> usize {
        if headers {
            ResponseLimit::Headers.bytes()
        } else {
            ResponseLimit::Metadata.bytes()
        }
    }

    async fn logout(mut self: Box<Self>) -> Result<(), Error> {
        if self.poisoned {
            // Nothing is read from an abandoned socket; dropping it closes it.
            return Ok(());
        }
        self.session
            .limit_response(ResponseLimit::Metadata)
            .logout()
            .await
            .map_err(|e| imap_error(e, false))
    }
}

#[cfg(test)]
mod test;
