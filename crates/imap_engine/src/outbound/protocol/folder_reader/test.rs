//! The IMAP reader against a scripted TLS server: exact commands, row parsing and
//! bounded chunks. The fake transport in the domain tests models the same contract.
use super::*;
use crate::domain::ids::{test_uid, test_uids};
use crate::domain::sync_core;
use std::sync::Mutex;
use tokio::io::{AsyncBufReadExt, BufReader};

struct Script {
    /// UID -> (flags, header). UID 2 answers without FLAGS (a partial row).
    messages: std::collections::BTreeMap<u32, (&'static str, String)>,
    /// Send one extra FETCH row without a UID.
    unidentified: bool,
    /// Announce this UID's header as a literal over the 25 MiB limit.
    oversized_header: Option<u32>,
}

struct Peer {
    reader: ProtocolFolderReader,
    commands: Arc<Mutex<Vec<String>>>,
    server: tokio::task::JoinHandle<()>,
}

fn rows(script: &Script, set: &str, headers: bool) -> Vec<u8> {
    let wanted = |uid: u32| {
        set.split(',').any(|part| match part.split_once(':') {
            Some((from, "*")) => uid >= from.parse::<u32>().unwrap(),
            Some((from, to)) => (from.parse().unwrap()..=to.parse().unwrap()).contains(&uid),
            None => part.parse::<u32>().unwrap() == uid,
        })
    };
    let mut out = Vec::new();
    for (seq, (uid, (flags, header))) in script.messages.iter().enumerate() {
        if !wanted(*uid) {
            continue;
        }
        let seq = seq + 1;
        if headers && script.oversized_header == Some(*uid) {
            // The size announcement alone must trip the literal guard.
            out.extend_from_slice(
                format!(
                    "* {seq} FETCH (UID {uid} BODY[HEADER] {{{}}}\r\n",
                    25 * 1024 * 1024 + 1
                )
                .as_bytes(),
            );
            return out;
        }
        let flags = if *uid == 2 {
            String::new()
        } else {
            format!(" FLAGS ({flags})")
        };
        let mut line = format!("* {seq} FETCH (UID {uid}{flags} MODSEQ ({}))", 10 + uid);
        if headers {
            line.truncate(line.len() - 1);
            out.extend_from_slice(
                format!(
                    "{line} INTERNALDATE \" 1-Jan-2024 00:00:00 +0000\" RFC822.SIZE {} EMAILID (E{uid}) BODY[HEADER] {{{}}}\r\n{header})\r\n",
                    header.len() + 10,
                    header.len()
                )
                .as_bytes(),
            );
        } else {
            out.extend_from_slice(format!("{line}\r\n").as_bytes());
        }
    }
    if script.unidentified {
        out.extend_from_slice(b"* 99 FETCH (FLAGS (\\Seen))\r\n");
    }
    out
}

async fn peer(script: Script) -> Peer {
    let (tls, pem) = smtp::retry_test::tls_config();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let commands = Arc::new(Mutex::new(Vec::new()));
    let seen = commands.clone();
    let script = Arc::new(script);
    let server = tokio::spawn(async move {
        loop {
            let (socket, _) = listener.accept().await.unwrap();
            let tls = tls.clone();
            let seen = seen.clone();
            let script = script.clone();
            tokio::spawn(async move {
                let Ok(mut socket) = tokio_rustls::TlsAcceptor::from(tls).accept(socket).await
                else {
                    return;
                };
                socket.write_all(b"* OK synthetic\r\n").await.unwrap();
                let mut socket = BufReader::new(socket);
                loop {
                    let mut line = String::new();
                    if !matches!(socket.read_line(&mut line).await, Ok(n) if n > 0) {
                        return;
                    }
                    let (tag, command) = line.trim_end().split_once(' ').unwrap();
                    if !command.starts_with("LOGIN") {
                        seen.lock().unwrap().push(command.to_owned());
                    }
                    let count = script.messages.len();
                    let next = script.messages.keys().last().map_or(1, |uid| uid + 1);
                    let reply = if command.starts_with("CAPABILITY") {
                        b"* CAPABILITY IMAP4rev1 CONDSTORE OBJECTID\r\n".to_vec()
                    } else if command.starts_with("STATUS") {
                        format!("* STATUS INBOX (MESSAGES {count} UIDNEXT {next} UIDVALIDITY 7 HIGHESTMODSEQ 42)\r\n").into_bytes()
                    } else if command.starts_with("SELECT") {
                        format!("* {count} EXISTS\r\n* OK [UIDVALIDITY 7] v\r\n* OK [UIDNEXT {next}] n\r\n* OK [HIGHESTMODSEQ 42] m\r\n").into_bytes()
                    } else if let Some(fetch) = command.strip_prefix("UID FETCH ") {
                        let set = fetch.split_whitespace().next().unwrap();
                        rows(&script, set, fetch.contains("BODY.PEEK[HEADER]"))
                    } else {
                        Vec::new()
                    };
                    let socket = socket.get_mut();
                    if socket.write_all(&reply).await.is_err()
                        || socket
                            .write_all(format!("{tag} OK done\r\n").as_bytes())
                            .await
                            .is_err()
                        || socket.flush().await.is_err()
                    {
                        return;
                    }
                }
            });
        }
    });
    let connector = Connector::new(crate::outbound::network::LocalEndpoints {
        addresses: std::collections::BTreeMap::from([(
            "smtp.example.net:993".into(),
            address.to_string(),
        )]),
        trust_root_pem: Some(pem),
    })
    .unwrap();
    let login = Login {
        endpoint: Endpoint {
            host: "smtp.example.net".into(),
            port: 993,
            tls: TlsMode::Implicit,
            username: "synthetic@example.net".into(),
        },
        password: Secret("synthetic-unused-password".into()),
    };
    let credentials = Credentials {
        features: None,
        binding: None,
        user_id: "synthetic".into(),
        email: "synthetic@example.net".into(),
        imap: login.clone(),
        smtp: login,
    };
    let transport = ProtocolTransport::new(connector);
    let reader = ProtocolFolderReader::open(&transport, &credentials)
        .await
        .unwrap();
    commands.lock().unwrap().clear();
    Peer {
        reader,
        commands,
        server,
    }
}

fn mailbox(count: u32) -> Script {
    Script {
        messages: (1..=count)
            .map(|uid| {
                (
                    uid,
                    ("\\Seen", format!("Message-ID: <{uid}@example.net>\r\n\r\n")),
                )
            })
            .collect(),
        unidentified: false,
        oversized_header: None,
    }
}

#[tokio::test]
async fn status_reads_counters_without_selecting() {
    let mut peer = peer(mailbox(3)).await;
    assert!(peer.reader.caps().condstore);
    let status = peer.reader.status("INBOX").await.unwrap().unwrap();
    assert_eq!(
        status,
        MailboxStatus {
            uid_validity: Some(UidValidity::new(7).unwrap()),
            uid_next: Some(UidNext::new(4).unwrap()),
            messages: 3,
            highest_modseq: Some(ModSeq::new(42).unwrap()),
        }
    );
    assert_eq!(
        *peer.commands.lock().unwrap(),
        ["STATUS \"INBOX\" (UIDVALIDITY UIDNEXT MESSAGES HIGHESTMODSEQ)"]
    );
    peer.server.abort();
}

#[tokio::test]
async fn a_window_streams_bounded_chunks_and_keeps_partial_and_unidentified_rows_visible() {
    let mut script = mailbox(3);
    script.unidentified = true;
    let mut peer = peer(script).await;
    let selected = peer.reader.select("INBOX").await.unwrap().unwrap();
    assert_eq!(selected.highest_modseq, ModSeq::new(42));
    peer.reader
        .fetch(
            FetchSet::Window(UidRange {
                first: Uid::new(1).unwrap(),
                last: Uid::new(3).unwrap(),
            }),
            FetchItems { headers: false },
            None,
        )
        .await
        .unwrap();
    let first = peer.reader.next_rows(2).await.unwrap().unwrap();
    assert_eq!(
        first
            .page
            .rows
            .iter()
            .map(|r| r.uid.get())
            .collect::<Vec<_>>(),
        [1, 2]
    );
    assert_eq!(
        first.page.rows[0].flags.as_deref(),
        Some(&["\\Seen".to_owned()][..])
    );
    assert_eq!(
        first.page.rows[1].flags, None,
        "a row without FLAGS is partial"
    );
    assert_eq!(first.page.rows[0].modseq, ModSeq::new(11));
    let second = peer.reader.next_rows(2).await.unwrap().unwrap();
    assert_eq!(
        second
            .page
            .rows
            .iter()
            .map(|r| r.uid.get())
            .collect::<Vec<_>>(),
        [3]
    );
    assert_eq!(second.page.unidentified, 1);
    assert!(peer.reader.next_rows(2).await.unwrap().is_none());
    let commands = peer.commands.lock().unwrap().clone();
    assert_eq!(commands.last().unwrap(), "UID FETCH 1:3 (UID FLAGS MODSEQ)");
    peer.server.abort();
}

#[tokio::test]
async fn changedsince_is_one_command_for_the_whole_folder() {
    let mut peer = peer(mailbox(3)).await;
    peer.reader.select("INBOX").await.unwrap();
    peer.reader
        .fetch(
            FetchSet::Stream(UidRange {
                first: Uid::new(1).unwrap(),
                last: Uid::new(3).unwrap(),
            }),
            FetchItems { headers: false },
            Some(ModSeq::new(12).unwrap()),
        )
        .await
        .unwrap();
    while peer.reader.next_rows(500).await.unwrap().is_some() {}
    let commands = peer.commands.lock().unwrap().clone();
    assert_eq!(
        commands.last().unwrap(),
        "UID FETCH 1:3 (UID FLAGS MODSEQ) (CHANGEDSINCE 12)"
    );
    peer.server.abort();
}

#[tokio::test]
async fn header_fetches_read_literals_dates_sizes_and_native_ids() {
    let mut peer = peer(mailbox(3)).await;
    peer.reader.select("INBOX").await.unwrap();
    peer.reader
        .fetch(
            FetchSet::Uids(vec![Uid::new(1).unwrap(), Uid::new(3).unwrap()]),
            FetchItems { headers: true },
            None,
        )
        .await
        .unwrap();
    let rows = peer.reader.next_rows(500).await.unwrap().unwrap();
    assert!(peer.reader.next_rows(500).await.unwrap().is_none());
    assert_eq!(
        rows.page
            .rows
            .iter()
            .map(|r| r.uid.get())
            .collect::<Vec<_>>(),
        [1, 3]
    );
    assert_eq!(
        rows.headers[&test_uid(3)],
        b"Message-ID: <3@example.net>\r\n\r\n"
    );
    let row = &rows.page.rows[1];
    assert_eq!(row.native.message_id.as_deref(), Some("o:RTM"));
    assert_eq!(row.size, Some(41));
    assert_eq!(
        row.internal_date,
        Some(
            chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&Utc)
        )
    );
    let commands = peer.commands.lock().unwrap().clone();
    assert_eq!(
        commands.last().unwrap(),
        "UID FETCH 1,3 (UID FLAGS MODSEQ INTERNALDATE RFC822.SIZE EMAILID THREADID BODY.PEEK[HEADER])"
    );
    peer.server.abort();
}

#[tokio::test]
async fn new_mail_is_one_fetch_with_headers() {
    let mut peer = peer(mailbox(3)).await;
    peer.reader.select("INBOX").await.unwrap();
    peer.reader
        .fetch(
            FetchSet::Window(UidRange {
                first: Uid::new(3).unwrap(),
                last: Uid::new(3).unwrap(),
            }),
            FetchItems { headers: true },
            None,
        )
        .await
        .unwrap();
    let rows = peer.reader.next_rows(500).await.unwrap().unwrap();
    assert_eq!(
        rows.page
            .rows
            .iter()
            .map(|r| r.uid.get())
            .collect::<Vec<_>>(),
        [3]
    );
    assert!(rows.headers.contains_key(&test_uid(3)));
    let fetches = peer
        .commands
        .lock()
        .unwrap()
        .iter()
        .filter(|c| c.starts_with("UID FETCH"))
        .count();
    assert_eq!(fetches, 1);
    peer.server.abort();
}

#[tokio::test]
async fn a_window_past_its_row_limit_is_abandoned_on_a_fresh_session() {
    let count = u32::try_from(sync_core::WINDOW_ROW_LIMIT).unwrap() + 5;
    let mut peer = peer(mailbox(count)).await;
    peer.reader.select("INBOX").await.unwrap();
    peer.reader
        .fetch(
            FetchSet::Window(UidRange {
                first: Uid::new(1).unwrap(),
                last: Uid::new(count).unwrap(),
            }),
            FetchItems { headers: false },
            None,
        )
        .await
        .unwrap();
    let mut seen = 0;
    let mut overflow = false;
    while let Some(rows) = peer.reader.next_rows(500).await.unwrap() {
        seen += rows.page.rows.len();
        overflow |= rows.overflow;
    }
    assert!(overflow);
    assert!(seen <= sync_core::WINDOW_ROW_LIMIT);
    // The abandoned socket is replaced only by the next command the caller grants.
    let selects = |peer: &Peer| {
        peer.commands
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.starts_with("SELECT"))
            .count()
    };
    assert_eq!(selects(&peer), 1);
    peer.reader
        .fetch(
            FetchSet::Window(UidRange {
                first: Uid::new(1).unwrap(),
                last: Uid::new(3).unwrap(),
            }),
            FetchItems { headers: false },
            None,
        )
        .await
        .unwrap();
    // The replacement session is selected and usable.
    assert_eq!(selects(&peer), 2);
    assert_eq!(
        peer.reader
            .next_rows(500)
            .await
            .unwrap()
            .unwrap()
            .page
            .rows
            .len(),
        3
    );
    peer.server.abort();
}

#[tokio::test]
async fn an_oversized_header_literal_is_isolated_and_reported_with_its_metadata() {
    let mut script = mailbox(3);
    script.oversized_header = Some(2);
    let mut peer = peer(script).await;
    peer.reader.select("INBOX").await.unwrap();
    peer.reader
        .fetch(
            FetchSet::Uids(vec![
                Uid::new(1).unwrap(),
                Uid::new(2).unwrap(),
                Uid::new(3).unwrap(),
            ]),
            FetchItems { headers: true },
            None,
        )
        .await
        .unwrap();
    let mut headers = std::collections::BTreeSet::new();
    let mut oversized = Vec::new();
    let mut rows = std::collections::BTreeSet::new();
    while let Some(chunk) = peer.reader.next_rows(500).await.unwrap() {
        headers.extend(chunk.headers.keys().map(|uid| uid.get()));
        oversized.extend(chunk.oversized.iter().map(|uid| uid.get()));
        rows.extend(chunk.page.rows.iter().map(|row| row.uid.get()));
    }
    assert_eq!(headers, [1, 3].into_iter().collect());
    assert_eq!(oversized, [2]);
    assert_eq!(
        rows,
        [1, 2, 3].into_iter().collect(),
        "the oversized UID keeps its metadata"
    );
    peer.server.abort();
}

#[tokio::test]
async fn every_exact_command_after_an_oversized_reply_is_a_separate_granted_attempt() {
    let mut script = mailbox(3);
    script.oversized_header = Some(2);
    let mut peer = peer(script).await;
    peer.reader.select("INBOX").await.unwrap();
    peer.commands.lock().unwrap().clear();
    peer.reader
        .fetch(
            FetchSet::Uids(vec![Uid::new(2).unwrap()]),
            FetchItems { headers: true },
            None,
        )
        .await
        .unwrap();
    // The wire commands each `next_rows` call sends, and its attempt markers.
    let mut calls = Vec::new();
    loop {
        let before = peer.commands.lock().unwrap().len();
        let rows = peer.reader.next_rows(500).await.unwrap();
        let sent = peer.commands.lock().unwrap()[before..].to_vec();
        let Some(rows) = rows else {
            assert!(sent.is_empty(), "{sent:?}");
            break;
        };
        calls.push((sent, rows.attempt_done, rows.more_attempts, rows.oversized));
    }
    assert_eq!(calls.len(), 2, "{calls:?}");
    // The oversized header reply ends its attempt and queues the metadata attempt;
    // nothing else goes out until the caller asks for it.
    let (sent, done, more, _) = &calls[0];
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].starts_with("UID FETCH 2 ") && sent[0].contains("BODY.PEEK[HEADER]"));
    assert!(*done && *more);
    // The granted attempt replaces the socket, then sends its one FETCH.
    let (sent, done, more, oversized) = &calls[1];
    assert_eq!(
        sent.iter().filter(|c| c.starts_with("UID FETCH")).count(),
        1,
        "{sent:?}"
    );
    assert!(sent.iter().any(|c| c.starts_with("SELECT")), "{sent:?}");
    assert!(
        sent.last().unwrap().starts_with("UID FETCH 2 ")
            && !sent.last().unwrap().contains("HEADER")
    );
    assert!(*done && !*more);
    assert_eq!(oversized, &test_uids(&[2]));
    peer.server.abort();
}
