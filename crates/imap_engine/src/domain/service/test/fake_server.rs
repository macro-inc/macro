//! An in-memory IMAP server for driver tests: folders with UIDs, flags, MODSEQ,
//! native ids and Gmail labels, a command transcript, and scripted mutations that
//! land before a chosen command so tests can change the mailbox mid-pass.
use super::*;
use crate::domain::sync_core::{MailboxStatus, NativeIds, ServerCaps, ServerRow, UidRange};
use std::collections::BTreeMap;
use std::sync::Mutex;

/// One stored message.
#[derive(Debug, Clone)]
pub(crate) struct FakeMessage {
    pub(crate) flags: Vec<String>,
    pub(crate) modseq: u64,
    pub(crate) header: Vec<u8>,
    pub(crate) body: Vec<u8>,
    pub(crate) internal_date: DateTime<Utc>,
    pub(crate) labels: Option<Vec<String>>,
    pub(crate) native: NativeIds,
}

impl FakeMessage {
    /// A plain message whose header carries `Message-ID: <{n}@example.net>`.
    pub(crate) fn numbered(n: u32) -> Self {
        Self {
            flags: Vec::new(),
            modseq: 0,
            header: format!(
                "From: sender@example.net\r\nTo: owner@example.net\r\nMessage-ID: <{n}@example.net>\r\nSubject: message {n}\r\n\r\n"
            )
            .into_bytes(),
            body: b"Body".to_vec(),
            internal_date: Utc.timestamp_opt(1_700_000_000 + i64::from(n), 0).unwrap(),
            labels: None,
            native: NativeIds::default(),
        }
    }
    pub(crate) fn size(&self) -> u32 {
        u32::try_from(self.header.len() + self.body.len()).unwrap()
    }
}

/// One server folder.
#[derive(Debug, Clone)]
pub(crate) struct FakeFolder {
    pub(crate) catalog: CatalogFolder,
    pub(crate) uid_validity: u32,
    pub(crate) uid_next: u32,
    pub(crate) highest_modseq: u64,
    pub(crate) messages: BTreeMap<u32, FakeMessage>,
    /// SELECT and STATUS answer NO.
    pub(crate) refuses: bool,
}

type Mutation = Box<dyn FnOnce(&mut FakeState) + Send>;

/// Server state behind the lock.
pub(crate) struct FakeState {
    pub(crate) caps: ServerCaps,
    /// Every login is rejected.
    pub(crate) reject_logins: bool,
    /// Keyed by wire path.
    pub(crate) folders: BTreeMap<String, FakeFolder>,
    /// Every command as `VERB arguments`, in order.
    pub(crate) transcript: Vec<String>,
    /// Mutations run just before the first command starting with the prefix.
    pending: Vec<(String, Mutation)>,
    /// Rows a FETCH answers without FLAGS, by (path, UID).
    pub(crate) partial: std::collections::BTreeSet<(String, u32)>,
    /// Header blocks reported over the per-message limit, by (path, UID).
    pub(crate) oversized: std::collections::BTreeSet<(String, u32)>,
    /// FETCH responses with one extra row that carries no UID.
    pub(crate) unidentified_rows: bool,
    /// UIDs a header FETCH leaves out although they exist, by (path, UID).
    pub(crate) omitted_headers: std::collections::BTreeSet<(String, u32)>,
    /// Most rows any completed full-scan window delivered.
    pub(crate) largest_window: usize,
    /// Full-scan windows abandoned for exceeding `WINDOW_ROW_LIMIT`.
    pub(crate) overflows: u32,
    /// Commands starting with one of these prefixes fail once, dropping the session.
    pub(crate) failures: Vec<String>,
    /// What Sent-copy reconciliation finds; None answers `Invalid`.
    pub(crate) sent_copy: Option<SentCopy>,
    /// Bytes the pass may still read; each delivered row charges its header and 64.
    pub(crate) transfer_left: usize,
    /// The next CHANGEDSINCE stream fails after its first chunk, dropping the session.
    pub(crate) fail_stream_read: bool,
    /// Every FETCH row is sent this many times (servers may repeat rows).
    pub(crate) repeat_rows: usize,
    /// The first chunk of the next CHANGEDSINCE stream takes this long.
    pub(crate) slow_stream: Option<std::time::Duration>,
    /// STATUS of these paths takes this long.
    pub(crate) slow_status: BTreeMap<String, std::time::Duration>,
    /// Exact FETCHes go out as attempts of at most this many UIDs, each its own
    /// command, as a real reader splits large or oversized batches.
    pub(crate) uid_attempt_size: Option<usize>,
    modseq: u64,
}

impl FakeState {
    fn next_modseq(&mut self) -> u64 {
        self.modseq += 1;
        self.modseq
    }
    /// Append a message and return its UID.
    pub(crate) fn append(&mut self, path: &str, mut message: FakeMessage) -> u32 {
        let modseq = self.next_modseq();
        let folder = self.folders.get_mut(path).expect("fake folder");
        let uid = folder.uid_next;
        folder.uid_next += 1;
        folder.highest_modseq = modseq;
        message.modseq = modseq;
        folder.messages.insert(uid, message);
        uid
    }
    /// Append at an explicit UID, as a server with sparse UIDs would assign it.
    pub(crate) fn append_at(&mut self, path: &str, uid: u32, mut message: FakeMessage) {
        let modseq = self.next_modseq();
        let folder = self.folders.get_mut(path).expect("fake folder");
        assert!(uid >= folder.uid_next, "UIDs only grow");
        folder.uid_next = uid + 1;
        folder.highest_modseq = modseq;
        message.modseq = modseq;
        folder.messages.insert(uid, message);
    }
    /// Expunge one UID.
    pub(crate) fn expunge(&mut self, path: &str, uid: u32) -> FakeMessage {
        let modseq = self.next_modseq();
        let folder = self.folders.get_mut(path).expect("fake folder");
        folder.highest_modseq = modseq;
        folder.messages.remove(&uid).expect("fake message")
    }
    /// Replace one message's flags.
    pub(crate) fn set_flags(&mut self, path: &str, uid: u32, flags: &[&str]) {
        let modseq = self.next_modseq();
        let folder = self.folders.get_mut(path).expect("fake folder");
        folder.highest_modseq = modseq;
        let message = folder.messages.get_mut(&uid).expect("fake message");
        message.flags = flags.iter().map(|f| (*f).to_owned()).collect();
        message.modseq = modseq;
    }
    /// Replace one Gmail message's labels.
    pub(crate) fn set_labels(&mut self, path: &str, uid: u32, labels: &[&str]) {
        let modseq = self.next_modseq();
        let folder = self.folders.get_mut(path).expect("fake folder");
        folder.highest_modseq = modseq;
        let message = folder.messages.get_mut(&uid).expect("fake message");
        message.labels = Some(labels.iter().map(|l| (*l).to_owned()).collect());
        message.modseq = modseq;
    }
    /// Another client's MOVE: the destination copy keeps native ids.
    pub(crate) fn move_message(&mut self, from: &str, uid: u32, to: &str) -> u32 {
        let message = self.expunge(from, uid);
        self.append(to, message)
    }
    /// The server recreates the folder: a new UIDVALIDITY and renumbered UIDs.
    pub(crate) fn recreate(&mut self, path: &str) {
        let folder = self.folders.get_mut(path).expect("fake folder");
        folder.uid_validity += 1;
        let messages = std::mem::take(&mut folder.messages);
        folder.uid_next = 1;
        for (_, message) in messages {
            folder.messages.insert(folder.uid_next, message);
            folder.uid_next += 1;
        }
    }
    fn status(&self, path: &str) -> Option<MailboxStatus> {
        let folder = self.folders.get(path)?;
        (!folder.refuses).then(|| MailboxStatus {
            uid_validity: Some(UidValidity::new(folder.uid_validity).unwrap()),
            uid_next: Some(UidNext::new(folder.uid_next).unwrap()),
            messages: u32::try_from(folder.messages.len()).unwrap(),
            highest_modseq: self
                .caps
                .condstore
                .then_some(folder.highest_modseq)
                .and_then(ModSeq::new),
        })
    }
    /// Rename a folder in the catalog; its id and contents stay.
    pub(crate) fn rename(&mut self, path: &str, name: &str) {
        self.folders
            .get_mut(path)
            .expect("fake folder")
            .catalog
            .folder
            .name = name.into();
    }
    /// Delete a folder from the server.
    pub(crate) fn delete_folder(&mut self, path: &str) {
        self.folders.remove(path);
    }
    fn run(&mut self, command: String) -> Result<(), Error> {
        if let Some(index) = self
            .failures
            .iter()
            .position(|prefix| command.starts_with(prefix.as_str()))
        {
            self.failures.remove(index);
            self.transcript.push(format!("{command} FAILED"));
            return Err(Error::ConnectionUnavailable);
        }
        let ready = self
            .pending
            .iter()
            .position(|(prefix, _)| command.starts_with(prefix.as_str()));
        if let Some(index) = ready {
            let (_, mutation) = self.pending.remove(index);
            mutation(self);
        }
        self.transcript.push(command);
        Ok(())
    }
}

/// The shared fake server; clone the `Arc` into the engine as its transport.
pub(crate) struct FakeServer(pub(crate) Mutex<FakeState>);

impl FakeServer {
    pub(crate) fn new(caps: ServerCaps) -> Arc<Self> {
        Arc::new(Self(Mutex::new(FakeState {
            caps,
            reject_logins: false,
            folders: BTreeMap::new(),
            transcript: Vec::new(),
            pending: Vec::new(),
            partial: Default::default(),
            oversized: Default::default(),
            unidentified_rows: false,
            omitted_headers: Default::default(),
            largest_window: 0,
            overflows: 0,
            failures: Vec::new(),
            sent_copy: None,
            transfer_left: usize::MAX,
            fail_stream_read: false,
            repeat_rows: 1,
            slow_stream: None,
            slow_status: BTreeMap::new(),
            uid_attempt_size: None,
            modseq: 0,
        })))
    }
    /// Add a monitored plain folder.
    pub(crate) fn folder(self: &Arc<Self>, id: &str, path: &str, role: FolderRole) -> Arc<Self> {
        self.add(CatalogFolder {
            folder: Folder {
                sync_enabled: true,
                id: id.into(),
                parent_id: None,
                name: path.into(),
                role,
                has_children: false,
                total_items: None,
            },
            path: path.into(),
            detected_role: Some(role),
            virtual_label: None,
            physical: true,
        })
    }
    /// Add any catalog entry. Label feeds share All Mail's path and are not physical.
    pub(crate) fn add(self: &Arc<Self>, catalog: CatalogFolder) -> Arc<Self> {
        let mut state = self.0.lock().unwrap();
        if catalog.physical {
            state.folders.insert(
                catalog.path.clone(),
                FakeFolder {
                    catalog,
                    uid_validity: 1,
                    uid_next: 1,
                    highest_modseq: 0,
                    messages: BTreeMap::new(),
                    refuses: false,
                },
            );
        } else {
            state.folders.insert(
                format!("feed:{}", catalog.folder.id),
                FakeFolder {
                    catalog,
                    uid_validity: 0,
                    uid_next: 1,
                    highest_modseq: 0,
                    messages: BTreeMap::new(),
                    refuses: true,
                },
            );
        }
        drop(state);
        self.clone()
    }
    /// Change the mailbox now.
    pub(crate) fn with<T>(&self, change: impl FnOnce(&mut FakeState) -> T) -> T {
        change(&mut self.0.lock().unwrap())
    }
    /// Change the mailbox just before the next command that starts with `prefix`.
    pub(crate) fn before(
        &self,
        prefix: &str,
        change: impl FnOnce(&mut FakeState) + Send + 'static,
    ) {
        self.0
            .lock()
            .unwrap()
            .pending
            .push((prefix.to_owned(), Box::new(change)));
    }
    /// Take the transcript so far.
    pub(crate) fn transcript(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap().transcript)
    }
}

struct FakeReader {
    server: Arc<FakeServer>,
    selected: Option<String>,
    rows: std::collections::VecDeque<(Option<ServerRow>, Option<Vec<u8>>, bool)>,
    fetching: bool,
    overflow: bool,
    /// The running FETCH asked for exact UIDs.
    exact: bool,
    /// The running FETCH is a CHANGEDSINCE stream; chunks delivered so far.
    stream_chunks: Option<u32>,
    deadline: Option<tokio::time::Instant>,
    /// An unsplit exact FETCH has not yet reported its attempt done; a real reader
    /// reports it even for an empty reply.
    exact_done_owed: bool,
    /// Split exact attempts still to send: their commands and rows.
    attempts: std::collections::VecDeque<(String, std::collections::VecDeque<FakeRow>)>,
}

type FakeRow = (Option<ServerRow>, Option<Vec<u8>>, bool);

fn row(uid: u32, message: &FakeMessage, partial: bool, modseq: bool) -> ServerRow {
    ServerRow {
        uid: Uid::new(uid).unwrap(),
        flags: (!partial).then(|| message.flags.clone()),
        modseq: modseq.then_some(message.modseq).and_then(ModSeq::new),
        labels: message.labels.clone(),
        internal_date: Some(message.internal_date),
        size: Some(message.size()),
        native: message.native.clone(),
    }
}

#[async_trait::async_trait]
impl FolderReader for FakeReader {
    fn caps(&self) -> ServerCaps {
        self.server.0.lock().unwrap().caps
    }
    async fn catalog(
        &mut self,
        _: &crate::domain::account_settings::FolderPreferences,
    ) -> Result<Vec<CatalogFolder>, Error> {
        let mut state = self.server.0.lock().unwrap();
        state.run("LIST".into())?;
        Ok(state.folders.values().map(|f| f.catalog.clone()).collect())
    }
    async fn status(&mut self, path: &str) -> Result<Option<MailboxStatus>, Error> {
        let delay = {
            let mut state = self.server.0.lock().unwrap();
            state.run(format!("STATUS {path}"))?;
            state.slow_status.get(path).copied()
        };
        if let Some(delay) = delay {
            tokio::time::sleep(delay).await;
        }
        Ok(self.server.0.lock().unwrap().status(path))
    }
    async fn select(&mut self, path: &str) -> Result<Option<MailboxStatus>, Error> {
        let mut state = self.server.0.lock().unwrap();
        state.run(format!("SELECT {path}"))?;
        let status = state.status(path);
        self.selected = status.is_some().then(|| path.to_owned());
        Ok(status)
    }
    async fn fetch(
        &mut self,
        set: FetchSet,
        items: FetchItems,
        changed_since: Option<ModSeq>,
    ) -> Result<(), Error> {
        let changed_since = changed_since.map(ModSeq::get);
        let path = self.selected.clone().ok_or(Error::ConnectionUnavailable)?;
        let mut state = self.server.0.lock().unwrap();
        let described = match &set {
            FetchSet::Window(UidRange { first, last })
            | FetchSet::Stream(UidRange { first, last }) => {
                format!("{first}:{last}")
            }
            FetchSet::Uids(uids) => uids
                .iter()
                .map(Uid::to_string)
                .collect::<Vec<_>>()
                .join(","),
        };
        let suffix = format!(
            "{}{}",
            if items.headers { " HEADERS" } else { "" },
            changed_since.map_or(String::new(), |modseq| format!(" CHANGEDSINCE {modseq}"))
        );
        let split = match &set {
            FetchSet::Uids(uids) => state.uid_attempt_size.map(|size| {
                uids.chunks(size.max(1))
                    .map(<[Uid]>::to_vec)
                    .collect::<Vec<_>>()
            }),
            _ => None,
        };
        if split.is_none() {
            state.run(format!("UID FETCH {described}{suffix}"))?;
        }
        let condstore = state.caps.condstore;
        let folder = state
            .folders
            .get(&path)
            .ok_or(Error::ConnectionUnavailable)?;
        let selected: Vec<u32> = match &set {
            FetchSet::Window(range) | FetchSet::Stream(range) => folder
                .messages
                .range(range.first.get()..=range.last.get())
                .map(|(uid, _)| *uid)
                .collect(),
            FetchSet::Uids(uids) => uids
                .iter()
                .map(|uid| uid.get())
                .filter(|uid| folder.messages.contains_key(uid))
                .filter(|uid| {
                    !items.headers || !state.omitted_headers.contains(&(path.clone(), *uid))
                })
                .collect(),
        };
        let mut rows = std::collections::VecDeque::new();
        for uid in selected {
            let message = &folder.messages[&uid];
            if changed_since.is_some_and(|modseq| message.modseq <= modseq) {
                continue;
            }
            let partial = state.partial.contains(&(path.clone(), uid));
            let oversized = items.headers && state.oversized.contains(&(path.clone(), uid));
            let header = (items.headers && !oversized).then(|| message.header.clone());
            for _ in 0..state.repeat_rows.max(1) {
                rows.push_back((
                    Some(row(uid, message, partial, condstore)),
                    header.clone(),
                    oversized,
                ));
            }
        }
        if state.unidentified_rows {
            rows.push_back((None, None, false));
        }
        self.overflow = false;
        self.exact = matches!(set, FetchSet::Uids(_));
        self.stream_chunks = matches!(set, FetchSet::Stream(_)).then_some(0);
        if matches!(set, FetchSet::Window(_)) {
            if rows.len() > crate::domain::sync_core::WINDOW_ROW_LIMIT {
                // A real reader abandons the FETCH on a fresh session after the limit.
                rows.truncate(crate::domain::sync_core::WINDOW_ROW_LIMIT + 1);
                self.overflow = true;
                state.overflows += 1;
            } else {
                state.largest_window = state.largest_window.max(rows.len());
            }
        }
        self.attempts.clear();
        self.exact_done_owed = matches!(set, FetchSet::Uids(_)) && split.is_none();
        if let Some(groups) = split {
            // Each attempt's command goes out when the caller reads it.
            for group in groups {
                let command = format!(
                    "UID FETCH {}{suffix}",
                    group
                        .iter()
                        .map(Uid::to_string)
                        .collect::<Vec<_>>()
                        .join(",")
                );
                let mine = rows
                    .iter()
                    .filter(|(row, _, _)| row.as_ref().is_some_and(|row| group.contains(&row.uid)))
                    .cloned()
                    .collect();
                self.attempts.push_back((command, mine));
            }
            rows.clear();
        }
        self.rows = rows;
        self.fetching = true;
        Ok(())
    }
    async fn next_rows(&mut self, max: usize) -> Result<Option<FetchedRows>, Error> {
        if !self.fetching {
            return Ok(None);
        }
        if self.exact
            && self.rows.is_empty()
            && let Some((command, rows)) = self.attempts.pop_front()
        {
            self.server.0.lock().unwrap().run(command)?;
            self.rows = rows;
            if self.rows.is_empty() {
                return Ok(Some(FetchedRows {
                    attempt_done: true,
                    more_attempts: !self.attempts.is_empty(),
                    ..FetchedRows::default()
                }));
            }
        }
        if let Some(chunks) = self.stream_chunks.as_mut() {
            let slow = {
                let mut state = self.server.0.lock().unwrap();
                if *chunks >= 1 && state.fail_stream_read {
                    state.fail_stream_read = false;
                    state.transcript.push("STREAM FAILED".into());
                    self.fetching = false;
                    return Err(Error::ConnectionUnavailable);
                }
                if *chunks == 0 {
                    state.slow_stream.take()
                } else {
                    None
                }
            };
            *chunks += 1;
            if let Some(slow) = slow {
                // A real reader drops a response still arriving at the deadline.
                let ready = tokio::time::Instant::now() + slow;
                let limit = self.deadline.map_or(ready, |deadline| deadline.min(ready));
                tokio::time::sleep_until(limit).await;
                if limit < ready {
                    self.server
                        .0
                        .lock()
                        .unwrap()
                        .transcript
                        .push("STREAM CUT".into());
                    self.rows.clear();
                    self.fetching = false;
                    return Ok(Some(FetchedRows {
                        cut: true,
                        ..FetchedRows::default()
                    }));
                }
            }
        }
        if self.rows.is_empty() {
            if std::mem::take(&mut self.exact_done_owed) {
                return Ok(Some(FetchedRows {
                    attempt_done: true,
                    ..FetchedRows::default()
                }));
            }
            self.fetching = false;
            return Ok(None);
        }
        let mut chunk = FetchedRows::default();
        for _ in 0..max {
            let Some((row, header, oversized)) = self.rows.pop_front() else {
                break;
            };
            let Some(row) = row else {
                chunk.page.unidentified += 1;
                continue;
            };
            {
                let mut state = self.server.0.lock().unwrap();
                let cost = 64 + header.as_ref().map_or(0, Vec::len);
                state.transfer_left = state.transfer_left.saturating_sub(cost);
            }
            if let Some(header) = header {
                chunk.headers.insert(row.uid, header);
            }
            if oversized {
                chunk.oversized.push(row.uid);
            }
            chunk.page.rows.push(row);
        }
        if self.overflow && self.rows.is_empty() {
            chunk.overflow = true;
            self.fetching = false;
        }
        chunk.attempt_done = self.exact && self.rows.is_empty();
        if chunk.attempt_done {
            self.exact_done_owed = false;
        }
        chunk.more_attempts = chunk.attempt_done && !self.attempts.is_empty();
        Ok(Some(chunk))
    }
    async fn abandon(&mut self) -> Result<(), Error> {
        if self.fetching {
            self.rows.clear();
            self.attempts.clear();
            self.fetching = false;
            self.server
                .0
                .lock()
                .unwrap()
                .transcript
                .push("ABANDON".into());
        }
        Ok(())
    }
    fn set_deadline(&mut self, deadline: tokio::time::Instant) {
        self.deadline = Some(deadline);
    }
    fn transfer_left(&self) -> usize {
        self.server.0.lock().unwrap().transfer_left
    }
    fn response_limit(&self, headers: bool) -> usize {
        if headers {
            26 * 1024 * 1024
        } else {
            16 * 1024 * 1024
        }
    }
    async fn logout(self: Box<Self>) -> Result<(), Error> {
        self.server.0.lock().unwrap().run("LOGOUT".into())
    }
}

#[async_trait::async_trait]
impl MailTransport for Arc<FakeServer> {
    async fn maintenance(&self) {}
    async fn disconnect(&self, _: Binding) -> Result<(), Error> {
        Ok(())
    }
    async fn verify(&self, _: &Credentials) -> Result<(), Error> {
        Ok(())
    }
    async fn verify_features(
        &self,
        _: &Credentials,
    ) -> Result<Option<crate::domain::server_features::ServerFeatures>, Error> {
        if self.with(|state| state.reject_logins) {
            return Err(Error::CredentialsRejected);
        }
        Ok(None)
    }
    async fn open_folders(&self, _: &Credentials) -> Result<Box<dyn FolderReader>, Error> {
        Ok(Box::new(FakeReader {
            server: self.clone(),
            selected: None,
            rows: Default::default(),
            fetching: false,
            overflow: false,
            exact: false,
            stream_chunks: None,
            deadline: None,
            exact_done_owed: false,
            attempts: Default::default(),
        }))
    }
    async fn message(
        &self,
        _: &Credentials,
        folder: &str,
        epoch: UidValidity,
        uid: Uid,
    ) -> Result<Option<RemoteMessage>, Error> {
        let uid = uid.get();
        let epoch = epoch.get();
        let state = self.0.lock().unwrap();
        let Some(folder) = state
            .folders
            .get(folder)
            .filter(|f| f.uid_validity == epoch)
        else {
            return Ok(None);
        };
        Ok(folder.messages.get(&uid).map(|m| RemoteMessage {
            gmail_labels: m.labels.clone(),
            uid: Uid::new(uid).unwrap(),
            flags: m.flags.clone(),
            mime: m.header.clone().into(),
            size: m.size(),
            received_at: m.internal_date,
            modseq: state
                .caps
                .condstore
                .then_some(m.modseq)
                .and_then(ModSeq::new),
            gmail_message_id: None,
            native_message_id: m.native.message_id.clone(),
            native_thread_id: m.native.thread_id.clone(),
        }))
    }
    async fn source(
        &self,
        _: &Credentials,
        folder: &str,
        epoch: UidValidity,
        uid: Uid,
    ) -> Result<Vec<u8>, Error> {
        let uid = uid.get();
        let epoch = epoch.get();
        let state = self.0.lock().unwrap();
        let message = state
            .folders
            .get(folder)
            .filter(|f| f.uid_validity == epoch)
            .and_then(|f| f.messages.get(&uid))
            .ok_or(Error::NotFound)?;
        Ok([message.header.as_slice(), message.body.as_slice()].concat())
    }
    async fn wait_change(
        &self,
        _: &Credentials,
        _: &[FolderState],
        _: u64,
    ) -> Result<WaitOutcome, Error> {
        Ok(WaitOutcome::Changed)
    }
    async fn wait_folder(
        &self,
        _: &Credentials,
        _: &FolderState,
        _: u64,
    ) -> Result<WaitOutcome, Error> {
        Ok(WaitOutcome::Changed)
    }
    async fn apply(
        &self,
        _: &Credentials,
        folder: &str,
        epoch: UidValidity,
        uid: Uid,
        action: RemoteAction,
    ) -> Result<RemoteWriteReceipt, ApplyError> {
        let uid = uid.get();
        let epoch = epoch.get();
        let mut state = self.0.lock().unwrap();
        if state
            .folders
            .get(folder)
            .is_none_or(|f| f.uid_validity != epoch)
        {
            return Err(ApplyError::NotStarted(Error::Conflict));
        }
        let action = match action {
            RemoteAction::IfUnchanged { action, .. } => *action,
            action => action,
        };
        match action {
            RemoteAction::Move(destination) => {
                state
                    .run(format!("UID MOVE {uid} {destination}"))
                    .map_err(ApplyError::NotStarted)?;
                let uidplus = state.caps.uidplus;
                let new_uid = state.move_message(folder, uid, &destination);
                let epoch = state.folders[&destination].uid_validity;
                Ok(RemoteWriteReceipt {
                    destination_uid: uidplus
                        .then_some((UidValidity::new(epoch).unwrap(), Uid::new(new_uid).unwrap())),
                })
            }
            RemoteAction::Flag { flag, enabled } => {
                state
                    .run(format!("UID STORE {uid} {flag}"))
                    .map_err(ApplyError::NotStarted)?;
                let mut flags = state.folders[folder].messages[&uid].flags.clone();
                flags.retain(|f| *f != flag);
                if enabled {
                    flags.push(flag);
                }
                let flags = flags.iter().map(String::as_str).collect::<Vec<_>>();
                state.set_flags(folder, uid, &flags);
                Ok(RemoteWriteReceipt::default())
            }
            _ => Err(ApplyError::NotStarted(Error::Invalid)),
        }
    }
    async fn submit(
        &self,
        _: &Credentials,
        _: &str,
        _: &[String],
        _: &[u8],
        _: tokio::time::Instant,
        _: &mut dyn SubmissionFence,
    ) -> Result<TransportSubmission, Error> {
        Err(Error::Invalid)
    }
    async fn save_sent(
        &self,
        _: &Credentials,
        _: &str,
        _: &[u8],
        append: Option<&mut dyn AppendGate>,
    ) -> Result<SentCopy, Error> {
        // The fake server's APPEND is the next command once it has a gate.
        if let Some(gate) = append {
            gate.open().await?;
        }
        self.0.lock().unwrap().sent_copy.ok_or(Error::Invalid)
    }
}
