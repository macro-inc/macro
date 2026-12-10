use email_service_rpc::api::{InboxWindow, RecentMailFolder, RecentRead};
use pretty_assertions::assert_eq;

use crate::{PersonaFiles, Route, ServedReads, WindowShape, parse_persona_file, route};

const READS: ServedReads = ServedReads {
    month: WindowShape {
        days: 30,
        limit: 500,
        texts: 100,
        snippet_chars: 500,
    },
    sent: WindowShape {
        days: 30,
        limit: 200,
        texts: 50,
        snippet_chars: 500,
    },
};

const ALL_FILES: PersonaFiles = PersonaFiles {
    newest: true,
    month: true,
    sent: true,
};

const NO_FILES: PersonaFiles = PersonaFiles {
    newest: false,
    month: false,
    sent: false,
};

const MONTH: RecentRead = RecentRead::Window(InboxWindow {
    folder: RecentMailFolder::Inbox,
    days: 30,
    limit: 500,
    texts: 100,
    snippet_chars: 500,
});

const SENT: RecentRead = RecentRead::Window(InboxWindow {
    folder: RecentMailFolder::Sent,
    days: 30,
    limit: 200,
    texts: 50,
    snippet_chars: 500,
});

#[test]
fn a_newest_read_is_served_from_the_newest_file_whatever_its_size() {
    let read = RecentRead::Newest {
        limit: 100,
        snippet_chars: Some(500),
    };
    assert_eq!(route(read, ALL_FILES, &READS), Route::Newest);

    let read = RecentRead::Newest {
        limit: 7,
        snippet_chars: None,
    };
    assert_eq!(route(read, ALL_FILES, &READS), Route::Newest);
}

#[test]
fn a_person_with_no_files_goes_to_the_email_service() {
    let newest = RecentRead::Newest {
        limit: 100,
        snippet_chars: None,
    };
    assert_eq!(route(newest, NO_FILES, &READS), Route::Forward);
    assert_eq!(route(MONTH, NO_FILES, &READS), Route::Forward);
    assert_eq!(route(SENT, NO_FILES, &READS), Route::Forward);
}

#[test]
fn exactly_the_month_and_sent_reads_are_served_from_their_files() {
    assert_eq!(route(MONTH, ALL_FILES, &READS), Route::Month);
    assert_eq!(route(SENT, ALL_FILES, &READS), Route::Sent);
}

#[test]
fn another_inbox_window_is_refused_for_a_person_with_a_month() {
    let read = RecentRead::Window(InboxWindow {
        folder: RecentMailFolder::Inbox,
        days: 7,
        limit: 500,
        texts: 100,
        snippet_chars: 500,
    });

    assert_eq!(
        route(read, ALL_FILES, &READS),
        Route::Refuse(
            "the bench's stand-in serves only the month read days=30 limit=500 texts=100 snippet_chars=500"
                .to_owned()
        )
    );
}

#[test]
fn the_month_read_in_the_sent_folder_is_refused_for_a_person_with_a_month() {
    let read = RecentRead::Window(InboxWindow {
        folder: RecentMailFolder::Sent,
        days: 30,
        limit: 500,
        texts: 100,
        snippet_chars: 500,
    });

    assert_eq!(
        route(read, ALL_FILES, &READS),
        Route::Refuse(
            "the bench's stand-in serves only the sent read days=30 limit=200 texts=50 snippet_chars=500"
                .to_owned()
        )
    );
}

#[test]
fn the_sent_read_is_refused_for_a_person_with_a_month_but_no_sent_file() {
    let files = PersonaFiles {
        newest: true,
        month: true,
        sent: false,
    };

    assert_eq!(
        route(SENT, files, &READS),
        Route::Refuse(
            "the bench's stand-in serves only the sent read days=30 limit=200 texts=50 snippet_chars=500"
                .to_owned()
        )
    );
}

#[test]
fn a_newest_file_alone_forwards_window_reads() {
    let files = PersonaFiles {
        newest: true,
        month: false,
        sent: false,
    };

    assert_eq!(route(MONTH, files, &READS), Route::Forward);
    assert_eq!(route(SENT, files, &READS), Route::Forward);
}

#[test]
fn the_reads_file_parses_as_the_bench_writes_it() {
    let reads: ServedReads = serde_json::from_str(
        r#"{"month":{"days":30,"limit":500,"texts":100,"snippet_chars":500},"sent":{"days":30,"limit":200,"texts":50,"snippet_chars":500}}"#,
    )
    .unwrap();

    assert_eq!(reads, READS);
}

#[test]
fn a_persona_file_parses_as_the_bench_writes_it() {
    let file = br#"{"messages":[
        {"inbox":"ada@example.com","from":{"email":"bob@example.com","name":"Bob"},
         "to":["ada@example.com"],"cc":[],"subject":"Lunch","snippet":"Are you free",
         "received_at":"2026-12-01T10:00:00.000Z","labels":["INBOX"]},
        {"inbox":"ada@example.com","from":{"email":"cy@example.com","name":"Cy"},
         "to":["ada@example.com"],"cc":["dee@example.com"],"subject":"Q4","snippet":null,
         "received_at":"2026-11-20T09:30:00.000Z","labels":["INBOX","IMPORTANT"]}
    ]}"#;

    let response = parse_persona_file(file).unwrap();

    assert_eq!(response.messages.len(), 2);
    assert!(response.unreadable_mailboxes.is_empty());
    let first = &response.messages[0];
    assert_eq!(first.inbox, "ada@example.com");
    assert_eq!(
        first.from.as_ref().map(|from| from.email.as_str()),
        Some("bob@example.com")
    );
    assert_eq!(first.snippet.as_deref(), Some("Are you free"));
    assert_eq!(
        first.received_at.map(|at| at.to_rfc3339()),
        Some("2026-12-01T10:00:00+00:00".to_owned())
    );
    let second = &response.messages[1];
    assert_eq!(second.snippet, None);
    assert_eq!(second.cc, vec!["dee@example.com".to_owned()]);
    assert_eq!(
        second.labels,
        vec!["INBOX".to_owned(), "IMPORTANT".to_owned()]
    );
}
