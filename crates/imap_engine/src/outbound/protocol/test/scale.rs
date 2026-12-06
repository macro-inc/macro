//! Real-server scale evidence for incremental synchronization: the engine's driver,
//! the IMAP reader and the PostgreSQL index against the docker/imap-lab Dovecot.
//! Each run seeds a new unique mailbox and never deletes mailbox data.
use super::*;
use crate::domain::inbound::ImapMailbox;
use crate::domain::service::{Engine, VerificationScopeKey};
use crate::domain::sync_core::{MailboxStatus, ServerCaps};
use crate::outbound::postgres::PgRepository;
use sqlx::PgPool;
use std::sync::{Arc, Mutex};
use std::time::Instant;

const APPEND_BATCH: usize = 1_000;
const BODY_SENTINEL: &str = "SYNTHETIC_SCALE_BODY_MUST_REMAIN_LAZY";

fn status_kib(field: &str) -> Option<u64> {
    std::fs::read_to_string("/proc/self/status")
        .ok()?
        .lines()
        .find_map(|line| {
            line.strip_prefix(field)?
                .split_ascii_whitespace()
                .next()?
                .parse()
                .ok()
        })
}

/// Reset VmHWM so the next reading is the peak of one pass (Linux `clear_refs` 5).
fn reset_peak() {
    // Writing 5 resets VmHWM to the current RSS (Linux 4.0+); a failed reset would
    // report the process-lifetime peak instead.
    std::fs::write("/proc/self/clear_refs", "5").expect("reset the peak RSS");
}

struct LabCipher(Credentials);
#[async_trait::async_trait]
impl CredentialCipher for LabCipher {
    async fn encrypt(&self, _: uuid::Uuid, _: &str, _: &Credentials) -> Result<Vec<u8>, Error> {
        Ok(vec![1])
    }
    async fn decrypt(&self, _: uuid::Uuid, _: &str, _: &[u8]) -> Result<Credentials, Error> {
        Ok(self.0.clone())
    }
}

/// Records every protocol command a pass issues.
struct Counting {
    inner: ProtocolTransport,
    commands: Arc<Mutex<Vec<String>>>,
}
struct CountingReader {
    inner: Box<dyn FolderReader>,
    commands: Arc<Mutex<Vec<String>>>,
}
#[async_trait::async_trait]
impl FolderReader for CountingReader {
    fn caps(&self) -> ServerCaps {
        self.inner.caps()
    }
    async fn catalog(
        &mut self,
        preferences: &crate::domain::account_settings::FolderPreferences,
    ) -> Result<Vec<CatalogFolder>, Error> {
        self.commands.lock().unwrap().push("LIST".into());
        self.inner.catalog(preferences).await
    }
    async fn status(&mut self, path: &str) -> Result<Option<MailboxStatus>, Error> {
        self.commands.lock().unwrap().push(format!("STATUS {path}"));
        self.inner.status(path).await
    }
    async fn select(&mut self, path: &str) -> Result<Option<MailboxStatus>, Error> {
        self.commands.lock().unwrap().push(format!("SELECT {path}"));
        self.inner.select(path).await
    }
    async fn fetch(
        &mut self,
        set: FetchSet,
        items: FetchItems,
        changed_since: Option<ModSeq>,
    ) -> Result<(), Error> {
        let changed_since = changed_since.map(ModSeq::get);
        let kind = match (&set, items.headers, changed_since) {
            (_, _, Some(_)) => "FETCH CHANGEDSINCE".to_owned(),
            (FetchSet::Window(_), _, _) => "FETCH WINDOW".to_owned(),
            (FetchSet::Stream(_), _, _) => "FETCH STREAM".to_owned(),
            (FetchSet::Uids(uids), _, _) => format!("FETCH HEADERS {}", uids.len()),
        };
        self.commands.lock().unwrap().push(kind);
        self.inner
            .fetch(set, items, changed_since.and_then(ModSeq::new))
            .await
    }
    async fn next_rows(&mut self, max: usize) -> Result<Option<FetchedRows>, Error> {
        self.inner.next_rows(max).await
    }
    async fn abandon(&mut self) -> Result<(), Error> {
        self.inner.abandon().await
    }
    fn set_deadline(&mut self, deadline: tokio::time::Instant) {
        self.inner.set_deadline(deadline);
    }
    fn transfer_left(&self) -> usize {
        self.inner.transfer_left()
    }
    fn response_limit(&self, headers: bool) -> usize {
        self.inner.response_limit(headers)
    }
    async fn logout(self: Box<Self>) -> Result<(), Error> {
        self.inner.logout().await
    }
}
#[async_trait::async_trait]
impl MailTransport for Counting {
    async fn maintenance(&self) {}
    async fn disconnect(&self, binding: Binding) -> Result<(), Error> {
        self.inner.disconnect(binding).await
    }
    async fn verify(&self, c: &Credentials) -> Result<(), Error> {
        self.inner.verify(c).await
    }
    async fn verify_features(
        &self,
        c: &Credentials,
    ) -> Result<Option<crate::domain::server_features::ServerFeatures>, Error> {
        self.inner.verify_features(c).await
    }
    async fn open_folders(&self, c: &Credentials) -> Result<Box<dyn FolderReader>, Error> {
        Ok(Box::new(CountingReader {
            inner: self.inner.open_folders(c).await?,
            commands: self.commands.clone(),
        }))
    }
    async fn message(
        &self,
        c: &Credentials,
        folder: &str,
        epoch: UidValidity,
        uid: Uid,
    ) -> Result<Option<RemoteMessage>, Error> {
        let uid = uid.get();
        let epoch = epoch.get();
        self.inner
            .message(
                c,
                folder,
                UidValidity::new(epoch).unwrap(),
                Uid::new(uid).unwrap(),
            )
            .await
    }
    async fn source(
        &self,
        c: &Credentials,
        folder: &str,
        epoch: UidValidity,
        uid: Uid,
    ) -> Result<Vec<u8>, Error> {
        let uid = uid.get();
        let epoch = epoch.get();
        self.inner
            .source(
                c,
                folder,
                UidValidity::new(epoch).unwrap(),
                Uid::new(uid).unwrap(),
            )
            .await
    }
    async fn wait_change(
        &self,
        c: &Credentials,
        committed: &[FolderState],
        idle: u64,
    ) -> Result<WaitOutcome, Error> {
        self.inner.wait_change(c, committed, idle).await
    }
    async fn wait_folder(
        &self,
        c: &Credentials,
        committed: &FolderState,
        idle: u64,
    ) -> Result<WaitOutcome, Error> {
        self.inner.wait_folder(c, committed, idle).await
    }
    async fn apply(
        &self,
        c: &Credentials,
        folder: &str,
        epoch: UidValidity,
        uid: Uid,
        action: RemoteAction,
    ) -> Result<RemoteWriteReceipt, ApplyError> {
        let uid = uid.get();
        let epoch = epoch.get();
        self.inner
            .apply(
                c,
                folder,
                UidValidity::new(epoch).unwrap(),
                Uid::new(uid).unwrap(),
                action,
            )
            .await
    }
    async fn submit(
        &self,
        c: &Credentials,
        from: &str,
        recipients: &[String],
        mime: &[u8],
        deadline: tokio::time::Instant,
        fence: &mut dyn SubmissionFence,
    ) -> Result<TransportSubmission, Error> {
        self.inner
            .submit(c, from, recipients, mime, deadline, fence)
            .await
    }
    async fn save_sent(
        &self,
        c: &Credentials,
        id: &str,
        mime: &[u8],
        append: Option<&mut dyn AppendGate>,
    ) -> Result<SentCopy, Error> {
        self.inner.save_sent(c, id, mime, append).await
    }
}

fn lab_transport() -> ProtocolTransport {
    let ca = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docker/imap-lab/generated/ca.pem"),
    )
    .expect("docker/imap-lab must have a generated trust root");
    ProtocolTransport::new(
        Connector::new(LocalEndpoints {
            addresses: BTreeMap::from([(
                "maillab.example.net:993".into(),
                "127.0.0.1:19993".into(),
            )]),
            trust_root_pem: Some(ca),
        })
        .expect("the task lab uses a valid TLS trust root"),
    )
}

fn lab_credentials(user: &str) -> Credentials {
    let login = Login {
        endpoint: Endpoint {
            host: "maillab.example.net".into(),
            port: 993,
            tls: TlsMode::Implicit,
            username: user.to_owned(),
        },
        password: Secret("pass".into()),
    };
    Credentials {
        features: None,
        binding: None,
        user_id: "synthetic-scale-owner".into(),
        email: user.to_owned(),
        imap: login.clone(),
        smtp: login,
    }
}

async fn seed(
    protocol: &ProtocolTransport,
    credentials: &Credentials,
    run: uuid::Uuid,
    count: usize,
) {
    let user = &credentials.email;
    let mut session = protocol
        .imap(&credentials.imap)
        .await
        .expect("verified TLS login to the task Dovecot lab");
    let capabilities = session.capabilities().await.unwrap();
    assert!(
        capabilities.has_str("MULTIAPPEND"),
        "Dovecot fixture must advertise MULTIAPPEND"
    );
    assert!(
        capabilities.has_str("LITERAL+"),
        "Dovecot fixture must advertise LITERAL+"
    );
    assert_eq!(
        session.select("INBOX").await.unwrap().exists,
        0,
        "a unique synthetic mailbox must start empty"
    );
    for first in (0..count).step_by(APPEND_BATCH) {
        let mut command = String::from("APPEND INBOX");
        for index in first..(first + APPEND_BATCH).min(count) {
            let mime = format!(
                "From: sender@example.net\r\nTo: {user}\r\nMessage-ID: <{run}.{index}@example.net>\r\nDate: Tue, 14 Nov 2023 22:13:20 +0000\r\nSubject: synthetic scale {index}\r\nContent-Type: text/plain\r\n\r\n{BODY_SENTINEL}\r\n{}\r\n",
                "0123456789abcdef".repeat(32)
            );
            command.push_str(&format!(" {{{}+}}\r\n", mime.len()));
            command.push_str(&mime);
        }
        timeout(
            Duration::from_secs(60),
            session.run_command_and_check_ok(command),
        )
        .await
        .expect("one MULTIAPPEND batch must finish within a minute")
        .expect("Dovecot must accept the complete MULTIAPPEND batch");
    }
    session.logout().await.unwrap();
}

/// One measured pass, repeated while the round budget cuts it short (as the actor does).
async fn pass(
    engine: &Engine,
    binding: Binding,
    commands: &Arc<Mutex<Vec<String>>>,
    pool: &PgPool,
    label: &str,
    count: usize,
) -> (Vec<String>, i64) {
    commands.lock().unwrap().clear();
    reset_peak();
    let wire_before =
        crate::outbound::network::WIRE_COMMAND_LINES.load(std::sync::atomic::Ordering::Relaxed);
    let started = Instant::now();
    let mut rounds = 0;
    loop {
        rounds += 1;
        match engine.sync_now(binding, SyncScope::All).await {
            // A yielded pass (`false`) is rerun at once, as the actor does.
            Ok(false) if rounds < MAX_ROUNDS => {}
            Ok(true) => break,
            Ok(false) => panic!("pass {label} still yielding after {MAX_ROUNDS} rounds"),
            Err(error) if rounds < MAX_ROUNDS => {
                eprintln!("imap_scale {label} round {rounds} ended early: {error:?}")
            }
            Err(error) => panic!("pass {label} did not finish in {MAX_ROUNDS} rounds: {error:?}"),
        }
    }
    let elapsed = started.elapsed();
    let commands = commands.lock().unwrap().clone();
    let indexed = sqlx::query_scalar!(
        "SELECT count(*) FROM imap_message_locations WHERE link_id = $1 AND vanished_at IS NULL AND message_id IS NOT NULL",
        binding.link_id
    )
    .fetch_one(pool)
    .await
    .unwrap();
    let wire = crate::outbound::network::WIRE_COMMAND_LINES
        .load(std::sync::atomic::Ordering::Relaxed)
        - wire_before;
    eprintln!(
        "imap_scale count={count} pass={label} rounds={rounds} ms={} wire_commands={wire} reader_calls={} selects={} fetches={} indexed={indexed:?} peak_rss_kib={:?} rss_kib={:?}",
        elapsed.as_millis(),
        commands.len(),
        commands.iter().filter(|c| c.starts_with("SELECT")).count(),
        commands.iter().filter(|c| c.starts_with("FETCH")).count(),
        status_kib("VmHWM:"),
        status_kib("VmRSS:"),
    );
    (commands, indexed.unwrap_or(0))
}

/// Rounds one measured pass may take; each yielded round reruns at once.
const MAX_ROUNDS: u32 = 400;

#[expect(
    clippy::disallowed_methods,
    reason = "developer knobs for reusing a seeded lab mailbox, not service configuration"
)]
async fn scale(pool: PgPool, count: usize) {
    let _ = tracing_subscriber::fmt()
        .with_test_writer()
        .with_max_level(tracing::Level::WARN)
        .with_span_events(tracing_subscriber::fmt::format::FmtSpan::CLOSE)
        .try_init();
    crate::outbound::postgres::test::schema(&pool).await;
    // IMAP_SCALE_USER reuses a preserved mailbox (for comparisons with another engine
    // on the same seed) instead of seeding a new one.
    let reuse = std::env::var("IMAP_SCALE_USER").ok();
    // IMAP_SCALE_OFFSET shifts the flagged and expunged UIDs, so a reused mailbox
    // still sees a real change.
    let offset = std::env::var("IMAP_SCALE_OFFSET")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    let run = uuid::Uuid::now_v7();
    let user = reuse
        .clone()
        .unwrap_or_else(|| format!("scale-{run}@example.net"));
    let credentials = lab_credentials(&user);
    let commands = Arc::new(Mutex::new(Vec::new()));
    let transport = Counting {
        inner: lab_transport(),
        commands: commands.clone(),
    };
    let seeding = Instant::now();
    if reuse.is_none() {
        timeout(
            Duration::from_secs(1800),
            seed(&transport.inner, &credentials, run, count),
        )
        .await
        .expect("seeding must finish within thirty minutes");
    }
    eprintln!(
        "imap_scale count={count} seed_ms={} mailbox={user}",
        seeding.elapsed().as_millis()
    );
    let link = uuid::Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_links(id,macro_id,provider)VALUES($1,'owner','IMAP')",
        link
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!("INSERT INTO imap_accounts(link_id,user_id,sync_generation,grant_generation,credential_ciphertext,state)VALUES($1,'owner',1,1,decode('01','hex'),$2)", link, serde_json::to_value(AccountState::default()).unwrap())
        .execute(&pool)
        .await
        .unwrap();
    let binding = Binding {
        link_id: link,
        sync_generation: SyncGeneration::new(1),
        grant_generation: GrantGeneration::new(1),
    };
    let engine = Engine::new_for_test(
        VerificationScopeKey::derive("synthetic-test-auth-key").unwrap(),
        Arc::new(PgRepository::new(pool.clone())),
        Arc::new(LabCipher(credentials.clone())),
        Arc::new(transport),
        tokio_util::task::TaskTracker::new(),
        tokio_util::sync::CancellationToken::new(),
    );
    let protocol = lab_transport();
    let server_count = |protocol: ProtocolTransport, credentials: Credentials| async move {
        let mut session = protocol.imap(&credentials.imap).await.unwrap();
        let exists = session.select("INBOX").await.unwrap().exists;
        session.logout().await.unwrap();
        i64::from(exists)
    };
    let (_, indexed) = pass(&engine, binding, &commands, &pool, "initial", count).await;
    // The initial pass is complete only when every server message is indexed.
    assert_eq!(
        indexed,
        server_count(lab_transport(), credentials.clone()).await
    );
    let (unchanged, _) = pass(&engine, binding, &commands, &pool, "unchanged", count).await;
    assert!(
        unchanged
            .iter()
            .all(|c| c == "LIST" || c.starts_with("STATUS")),
        "an unchanged mailbox costs one STATUS per folder: {unchanged:?}"
    );
    // One flag change, then one expunge, made by another client. The flag is toggled
    // against what the index holds now (a reused seed may carry it already), and the
    // index is checked right after the measured pass, before the expunge scan.
    // The seed's only large folder is INBOX, so the UID names one location.
    let target = count / 2 + offset;
    let flagged_in_index = || async {
        sqlx::query_scalar!(
            "SELECT flags FROM imap_message_locations WHERE link_id = $1 AND uid = $2 AND vanished_at IS NULL",
            link,
            i64::try_from(target).unwrap(),
        )
        .fetch_all(&pool)
        .await
        .unwrap()
        .iter()
        .flatten()
        .any(|flag| flag == "\\Flagged")
    };
    let was_flagged = flagged_in_index().await;
    let mut session = protocol.imap(&credentials.imap).await.unwrap();
    session.select("INBOX").await.unwrap();
    session
        .run_command_and_check_ok(format!(
            "UID STORE {target} {}FLAGS (\\Flagged)",
            if was_flagged { "-" } else { "+" }
        ))
        .await
        .unwrap();
    session.logout().await.unwrap();
    let (flagged, _) = pass(&engine, binding, &commands, &pool, "one_flag", count).await;
    assert_eq!(
        flagged_in_index().await,
        !was_flagged,
        "the flag change reached the index in the measured pass"
    );
    let mut session = protocol.imap(&credentials.imap).await.unwrap();
    session.select("INBOX").await.unwrap();
    session
        .run_command_and_check_ok(format!(
            "UID STORE {} +FLAGS.SILENT (\\Deleted)",
            count / 3 + offset
        ))
        .await
        .unwrap();
    // On a 300k mailbox the lab server can outlast the client's read timeout while it
    // rewrites its index; the expunge still completes. Confirm it on a new session.
    if session.run_command_and_check_ok("EXPUNGE").await.is_ok() {
        session.logout().await.unwrap();
    } else {
        let mut check = protocol.imap(&credentials.imap).await.unwrap();
        check.select("INBOX").await.unwrap();
        let left = check
            .uid_search(format!("UID {}", count / 3 + offset))
            .await
            .unwrap();
        assert!(left.is_empty(), "the expunge did not complete");
        check.logout().await.unwrap();
    }
    let (_, indexed) = pass(&engine, binding, &commands, &pool, "one_expunge", count).await;
    assert_eq!(
        indexed,
        server_count(lab_transport(), credentials.clone()).await
    );
    assert_eq!(
        flagged.iter().filter(|c| c.starts_with("FETCH")).count(),
        1,
        "one FETCH for one flag change: {flagged:?}"
    );
    let indexed = sqlx::query_scalar!(
        "SELECT count(*) FROM imap_message_locations WHERE link_id = $1 AND vanished_at IS NULL AND message_id IS NOT NULL",
        link
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    if reuse.is_none() {
        assert_eq!(indexed, Some(i64::try_from(count - 1).unwrap()));
    } else {
        eprintln!("imap_scale count={count} reused={user} indexed={indexed:?}");
    }
}

#[sqlx::test(migrations = false)]
#[ignore = "requires docker/imap-lab; seeds a new unique 1000-message mailbox"]
async fn real_tls_incremental_sync_of_one_thousand_messages(pool: PgPool) {
    scale(pool, 1_000).await;
}

#[sqlx::test(migrations = false)]
#[ignore = "requires docker/imap-lab; seeds a new unique 100000-message mailbox"]
async fn real_tls_incremental_sync_of_one_hundred_thousand_messages(pool: PgPool) {
    scale(pool, 100_000).await;
}

#[sqlx::test(migrations = false)]
#[ignore = "requires docker/imap-lab; seeds a new unique 300000-message mailbox"]
async fn real_tls_incremental_sync_of_three_hundred_thousand_messages(pool: PgPool) {
    scale(pool, 300_000).await;
}
