use std::collections::HashSet;

use super::*;
use crate::search::call_records::CallRecordSearchMode;
use crate::search::documents::DocumentSearchMode;

use crate::search::builder::updated_at_sort;
use chrono::Utc;
use opensearch_query_builder::ToOpenSearchJson;
use search_cursor_types::{MISSING_HIT_ID, SearchMethodCursor};

#[test]
fn author_only_channel_match_without_highlight_keeps_deep_link() {
    let channel_id = uuid::Uuid::now_v7();
    let message_id = uuid::Uuid::now_v7();
    for thread in [None, Some(uuid::Uuid::now_v7())] {
        let source = UnifiedSearchIndex::from_matched(
            &["channels".into()],
            serde_json::json!({
                "entity_id": channel_id, "message_id": message_id,
                "thread_id": thread.unwrap_or(message_id), "channel_type": "private",
                "sender_id": "macro|system@macro.com", "mentions": [],
                "imported_author": "quartzarchivebot"
            }),
        )
        .unwrap();
        let hits = expand_hit_into_search_hits(Hit {
            source,
            index: "channels_v2".into(),
            matched_queries: vec!["channels".into()],
            score: Some(1.0),
            highlight: None,
            inner_hits: None,
        });
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].entity_id, channel_id);
        let Some(SearchGotoContent::Channels(goto)) = &hits[0].goto else {
            panic!("channel hit must retain a deep link without highlights");
        };
        assert_eq!(goto.channel_message_id, message_id);
        assert_eq!(goto.thread_id, thread);
        assert_eq!(goto.sender_id, "macro|system@macro.com");
    }
}

#[test]
fn agent_sessions_expand_and_paginate_as_entities_not_messages() {
    let session_id = uuid::Uuid::from_u128(1);
    let next_id = uuid::Uuid::from_u128(2);
    let session = Hit {
        index: "agent_sessions".into(),
        matched_queries: vec!["agent_sessions".into()],
        score: Some(1.0),
        source: serde_json::json!({
            "agent_session_id": session_id,
            "updated_at_millis": 1783000000000_i64,
        }),
        highlight: None,
        inner_hits: Some(serde_json::json!({
            "agent_term_0": {"hits": {"hits": [
                {"_id": "user", "_source": {"message_turn": 0, "author": "user"},
                 "highlight": {"content": ["<macro_em>match</macro_em>"]}},
                {"_id": "agent", "_source": {"message_turn": 0, "author": "agent"},
                 "highlight": {"content": ["<macro_em>match</macro_em>"]}}
            ]}}
        })),
    };
    let (hits, cursor) = paginate_unified_hits(
        vec![session, doc_hit_with_chunks(next_id, 1782999999000, 1)],
        1,
    );
    assert_eq!(hits.len(), 2);
    assert!(hits.iter().all(|hit| hit.entity_id == session_id));
    let SearchCursorOption::NotDone(Some(SearchMethodCursor::UpdatedAt { entity_id, .. })) = cursor
    else {
        panic!("expected a continuation anchored on the session")
    };
    assert_eq!(entity_id, session_id);
    let split = hits.into_iter().split_search_response();
    assert_eq!(split.agent_session.len(), 2);
    assert!(
        split.chat.is_empty(),
        "agent sessions are not legacy DCS chats"
    );
}

#[test]
fn expand_document_name_highlight_yields_name_hit_without_goto() {
    use std::collections::HashMap;
    use uuid::Uuid;

    let entity_id = "00000000-0000-0000-0000-000000000001"
        .parse::<Uuid>()
        .unwrap();
    // A parent document whose name matched: a top-level `document_name`
    // highlight, no inner_hits (the content branch did not match).
    let hit = Hit {
        index: "documents_v2".to_string(),
        matched_queries: vec!["documents".to_string()],
        score: Some(2.0),
        source: UnifiedSearchIndex::Document(DocumentIndex {
            entity_id,
            document_name: "Q3 Report".to_string(),
            owner_id: "alice".to_string(),
            file_type: "md".to_string(),
            updated_at_millis: Some(1_779_000_000_000),
        }),
        highlight: Some(HashMap::from([(
            "document_name".to_string(),
            vec!["Q3 <macro_em>Rep</macro_em>ort".to_string()],
        )])),
        inner_hits: None,
    };

    let results = expand_hit_into_search_hits(hit);
    assert_eq!(results.len(), 1, "name-only match yields a single hit");
    assert_eq!(results[0].entity_id, entity_id);
    assert!(
        results[0].goto.is_none(),
        "a name match carries no chunk goto so grouping treats it as a name result"
    );
    assert_eq!(
        results[0].highlight.name.as_deref(),
        Some("Q3 <macro_em>Rep</macro_em>ort")
    );
}

#[test]
fn test_deserialization() -> anyhow::Result<()> {
    let json = serde_json::json!({
      "took": 20,
      "timed_out": false,
      "_shards": {
        "total": 15,
        "successful": 15,
        "skipped": 0,
        "failed": 0
      },
      "hits": {
        "total": {
          "value": 739,
          "relation": "eq"
        },
        "max_score": 27.399992,
        "hits": [
          {
            "_index": "emails",
            "_id": "019a5a07-a1ed-7342-93a7-861582b59a55:019a5a07-b09d-7af9-b6ce-98bced9353d2",
            "_score": 27.399992,
            "_source": {
              "cc": [
                "hutch@macro.com",
                "review_requested@noreply.github.com"
              ],
              "bcc": [],
              "subject": "[macro-inc/macro-api] chore: improve ws api gateway authorizer lambda (PR #2520)",
              "message_id": "019a5a07-b09d-7af9-b6ce-98bced9353d2",
              "entity_id": "019a5a07-a1ed-7342-93a7-861582b59a55",
              "link_id": "01976c0a-7554-719c-a2fc-d4dcf7e8a8bf",
              "content": "## Summary\ntype safety + better deny policy\n## Screenshots, GIFs, and Videos\n## Checklist\n* Included (`MACRO-N`) in the PR title.\n* QA'd\nTests for PR (pick one):\n* N/A\n* 🤖 Automated\n#### You can view, comment on, or merge this pull request online at:\nhttps://github.com/macro-inc/macro-api/pull/2520\n#### Commit Summary\n* 20b26f7 update\n* f39426a make it TS\n#### File Changes\n(6 files)\n* **A** websocket/handlers/authorization-handler/.gitignore (5)\n* **D** websocket/handlers/authorization-handler/index.js (105)\n* **A** websocket/handlers/authorization-handler/index.ts (159)\n* **M** websocket/handlers/authorization-handler/package.json (10)\n* **A** websocket/handlers/authorization-handler/tsconfig.json (18)\n* **M** websocket/infra/index.ts (65)\n#### Patch Links:\n* https://github.com/macro-inc/macro-api/pull/2520.patch\n* https://github.com/macro-inc/macro-api/pull/2520.diff\n—\nReply to this email directly, view it on GitHub, or unsubscribe.\nYou are receiving this because your review was requested.Message ID: <macro-inc/macro-api/pull/2520@github.com>",
              "labels": [
                "github",
                "CATEGORY_PERSONAL",
                "UNREAD",
                "IMPORTANT"
              ],
              "thread_id": "019a5a07-a1ed-7342-93a7-861582b59a55",
              "sent_at_millis": 1762447040000_i64,
              "sender": "notifications@github.com",
              "user_id": "macro|hutch@macro.com",
              "updated_at_millis": 1762447044000_i64,
              "recipients": [
                "macro-api@noreply.github.com"
              ]
            },
            "highlight": {
              "content": [
                ":\n* N/A\n* 🤖 Automated\n#### You can view, comment on, or merge this pull request online at:\nhttps://<macro_em>github.com</macro_em>",
                "* f39426a make it TS\n#### File Changes\n(6 files)\n* **A** websocket/handlers/authorization-handler/.<macro_em>gitignore</macro_em>",
                "authorization-handler/tsconfig.json (18)\n* **M** websocket/infra/index.ts (65)\n#### Patch Links:\n* https://<macro_em>github.com</macro_em>",
                "/macro-inc/macro-api/pull/2520.patch\n* https://<macro_em>github.com</macro_em>/macro-inc/macro-api/pull/2520.diff\n—\nReply",
                "to this email directly, view it on <macro_em>GitHub</macro_em>, or unsubscribe.",
                "You are receiving this because your review was requested.Message ID: <macro-inc/macro-api/pull/2520@<macro_em>github.com</macro_em>"
              ]
            }
          },
          {
            "_index": "emails",
            "_id": "01999c74-fb30-7c8a-b334-16035ee46783:01999c75-1c32-7cf4-a168-7741881ceec3",
            "_score": 22.173065,
            "_source": {
              "cc": [],
              "bcc": [],
              "subject": "From IaC to AI Platform Engineering: Insights You Can’t Afford to Miss",
              "message_id": "01999c75-1c32-7cf4-a168-7741881ceec3",
              "entity_id": "01999c74-fb30-7c8a-b334-16035ee46783",
              "link_id": "01976c0a-7554-719c-a2fc-d4dcf7e8a8bf",
              "content": "Learn, connect, and explore the future of IaC, platform engineering, DevOps, and AI.\n pulumi email banner \nHi Will,\nPulumi is on the move, bringing together communities of builders who are pushing the boundaries of Platform Engineering and DevOps with AI.\nThis is where new ideas surface, best practices are shared first, and the conversations shaping tomorrow’s infrastructure are happening now. Don't miss your chance to be part of it!\n### Pulumi User Groups (PUG) Meetups\nOct 1  São Paulo, BR   Sao Paulo PUG: Evento de Lançamento - Do IaC ao Platform Engineering \nOct 9  Copenhagen, DK PUG In-Person Meetup Nº 1: Discover AI in a DevOps World\nOct 22 London, UK     PUG In-Person Meetup Nº 3: Building Better Platforms with Pulumi IDP\nOct 29 Tel Aviv, IL    In-Person Meetup Nº 2: Platform Engineering and DevOps in the Age of AI \n### Events & Conferences\nOct 8     Copenhagen, DK     Join Engin Diri, Senior Solutions Architect at Pulumi, for his talk on GitOps Promotion Tools to add to your GitOps Toolkit in 2025. \nOct 17    Santa Monica, CA  AWS MCP Hackathon\nOct 27–29 San Francisco, CA TechCrunch Disrupt\nOct 29    Bellevue, WA      MCP Academy\nWe hope to see you soon!\nHappy building,\nThe Pulumi Team\n ai-workshop-series-banner \n cloud-red \nTry Pulumi\n docs \nView Docs\ntwitter         GitHub-Mark-120px-plus      linkedin         youtube-play         slack-2 \n© 2025 Pulumi. All rights reserved.\nPulumi Corporation, Two Union Square, 601 Union St, Pulumi Suite 1415, Seattle, WA 98101\nUnsubscribe Manage preferences",
              "labels": [
                "INBOX",
                "CATEGORY_PROMOTIONS"
              ],
              "sent_at": 1759241406,
              "thread_id": "01999c74-fb30-7c8a-b334-16035ee46783",
              "updated_at": 1759266586,
              "sent_at_millis": 1759241406000_i64,
              "sender": "events@pulumi.com",
              "user_id": "macro|hutch@macro.com",
              "updated_at_millis": 1759266586000_i64,
              "recipients": [
                "hutch@macro.com"
              ]
            },
            "highlight": {
              "content": [
                "Oct 8     Copenhagen, DK     Join Engin Diri, Senior Solutions Architect at Pulumi, for his talk on <macro_em>GitOps</macro_em>",
                "Promotion Tools to add to your <macro_em>GitOps</macro_em> Toolkit in 2025.",
                "The Pulumi Team\n ai-workshop-series-banner \n cloud-red \nTry Pulumi\n docs \nView Docs\ntwitter         <macro_em>GitHub</macro_em>-Mark"
              ]
            }
          },
          {
            "_index": "documents",
            "_id": "013021c7-5e14-4aab-855e-01413fff85dc:77",
            "_score": 18.047625,
            "_source": {
              "document_name": "Rust for Rustaceans Idiomatic Programming for Experienced Developers (1)",
              "updated_at": 1752523635,
              "updated_at_millis": 1752523635000_i64,
              "file_type": "pdf",
              "owner_id": "macro|teo@macro.com",
              "document_id": "013021c7-5e14-4aab-855e-01413fff85dc",
              "document_version_id": 10091,
              "entity_id": "013021c7-5e14-4aab-855e-01413fff85dc",
              "content": "74   Chapter 6\r\n[patch.crates-io]\r\n# use a local (presumably modified) source\r\nregex = { path = \"/home/jon/regex\" }\r\n# use a modification on a git branch\r\nserde = { git = \"https://github.com/serde-rs/serde.git\", branch = \"faster\" }\r\n# patch a git dependency\r\n[patch.'https://github.com/jonhoo/project.git']\r\nproject = { path = \"/home/jon/project\" }\r\nListing 6-6: Overriding dependency sources in Cargo.toml using [patch]\r\nEven if you patch a dependency, Cargo takes care to check the crate \r\nversions so that you don’t accidentally end up patching the wrong major version of a crate. If you for some reason transitively depend on multiple major \r\nversions of the same crate, you can patch each one by giving them distinct \r\nidentifiers, as shown in Listing 6-7.\r\n[patch.crates-io]\r\nnom4 = { path = \"/home/jon/nom4\", package = \"nom\" }\r\nnom5 = { path = \"/home/jon/nom5\", package = \"nom\" }\r\nListing 6-7: Overriding multiple versions of the same crate in Cargo.toml using [patch]\r\nCargo will look at the Cargo.toml inside each path, realize that /nom4\r\ncontains major version 4 and that /nom5 contains major version 5, and patch \r\nthe two versions appropriately. The package keyword tells Cargo to look for a \r\ncrate by the name nom in both cases instead of using the dependency identifiers (the part on the left) as it does by default. You can use package this way \r\nin your regular dependencies as well to rename a dependency!\r\nKeep in mind that patches are not taken into account in the package \r\nthat’s uploaded when you publish a crate. A crate that depends on your \r\ncrate will use only its own [patch] section (which may be empty), not that of \r\nyour crate!\r\nCR ATES VS. PACKAGES\r\nYou may wonder what the difference between a package and a crate is. \r\nThese two terms are often used interchangeably in informal contexts, but they \r\nalso have specific definitions that vary depending on whether you’re talking \r\nabout the Rust compiler, Cargo, crates.io, or something else. I personally think \r\nof a crate as a Rust module hierarchy starting at a root .rs file (one where you \r\ncan use crate-level attributes like #![feature])—usually something like lib.rs or \r\nmain.rs. In contrast, a package is a collection of crates and metadata, so essentially all that’s described by a Cargo.toml file. That may include a library crate, \r\nmultiple binary crates, some integration test crates, and maybe even multiple \r\nworkspace members that themselves have Cargo.toml files.\r\nIntermediate Rust (Early Access) © 2022 by Jon Gjengset ",
              "node_id": "77"
            },
            "highlight": {
              "content": [
                "local (presumably modified) source\r\nregex = { path = \"/home/jon/regex\" }\r\n# use a modification on a <macro_em>git</macro_em>",
                "branch\r\nserde = { <macro_em>git</macro_em> = \"https://<macro_em>github.com</macro_em>/serde-rs/serde.git\", branch = \"faster\" }\r\n# patch a <macro_em>git</macro_em>",
                "https://<macro_em>github.com</macro_em>/jonhoo/project.git']\r\nproject = { path = \"/home/jon/project\" }\r\nListing 6-6: Overriding"
              ]
            }
          },
          {
            "_index": "emails",
            "_id": "019a3002-d9ff-79ad-9a5f-c3116b5b229a:019a3002-da01-71aa-aed0-3d699723ba58",
            "_score": 17.734608,
            "_source": {
              "cc": [],
              "bcc": [],
              "subject": "[GitHub] A personal access token (classic) has been regenerated for your account",
              "message_id": "019a3002-da01-71aa-aed0-3d699723ba58",
              "entity_id": "019a3002-d9ff-79ad-9a5f-c3116b5b229a",
              "link_id": "01976c0a-7554-719c-a2fc-d4dcf7e8a8bf",
              "content": "Hey whutchinson98!\r\n\r\nA personal access token (classic) \"zephyr\" with notifications scopes was recently regenerated for your account. Visit https://github.com/settings/tokens for more information.\r\n\r\nTo see this and other security events for your account, visit https://github.com/settings/security-log\r\n\r\nIf you run into problems, please contact support by visiting https://github.com/contact\r\n\r\nThanks,\r\nThe GitHub Team",
              "labels": [
                "INBOX",
                "CATEGORY_UPDATES",
                "UNREAD"
              ],
              "sent_at": 1761742081,
              "thread_id": "019a3002-d9ff-79ad-9a5f-c3116b5b229a",
              "updated_at": 1761742084,
              "sent_at_millis": 1761742081000_i64,
              "sender": "noreply@github.com",
              "user_id": "macro|hutch@macro.com",
              "updated_at_millis": 1761742084000_i64,
              "recipients": [
                "will@thehutchery.com"
              ]
            },
            "highlight": {
              "content": [
                "Visit https://<macro_em>github.com</macro_em>/settings/tokens for more information.",
                "To see this and other security events for your account, visit https://<macro_em>github.com</macro_em>/settings/security-log",
                "If you run into problems, please contact support by visiting https://<macro_em>github.com</macro_em>/contact\r\n\r\nThanks",
                ",\r\nThe <macro_em>GitHub</macro_em> Team"
              ]
            }
          },
          {
            "_index": "documents",
            "_id": "71ff8822-b421-4cab-b23e-f65355bf90d4:77",
            "_score": 17.689163,
            "_source": {
              "document_name": "Rust for Rustaceans Idiomatic Programming for Experienced Developers (1)",
              "updated_at": 1752522588,
              "updated_at_millis": 1752522588000_i64,
              "file_type": "pdf",
              "owner_id": "macro|teo@macro.com",
              "document_id": "71ff8822-b421-4cab-b23e-f65355bf90d4",
              "document_version_id": 511386,
              "entity_id": "71ff8822-b421-4cab-b23e-f65355bf90d4",
              "content": "74   Chapter 6\r\n[patch.crates-io]\r\n# use a local (presumably modified) source\r\nregex = { path = \"/home/jon/regex\" }\r\n# use a modification on a git branch\r\nserde = { git = \"https://github.com/serde-rs/serde.git\", branch = \"faster\" }\r\n# patch a git dependency\r\n[patch.'https://github.com/jonhoo/project.git']\r\nproject = { path = \"/home/jon/project\" }\r\nListing 6-6: Overriding dependency sources in Cargo.toml using [patch]\r\nEven if you patch a dependency, Cargo takes care to check the crate \r\nversions so that you don’t accidentally end up patching the wrong major version of a crate. If you for some reason transitively depend on multiple major \r\nversions of the same crate, you can patch each one by giving them distinct \r\nidentifiers, as shown in Listing 6-7.\r\n[patch.crates-io]\r\nnom4 = { path = \"/home/jon/nom4\", package = \"nom\" }\r\nnom5 = { path = \"/home/jon/nom5\", package = \"nom\" }\r\nListing 6-7: Overriding multiple versions of the same crate in Cargo.toml using [patch]\r\nCargo will look at the Cargo.toml inside each path, realize that /nom4\r\ncontains major version 4 and that /nom5 contains major version 5, and patch \r\nthe two versions appropriately. The package keyword tells Cargo to look for a \r\ncrate by the name nom in both cases instead of using the dependency identifiers (the part on the left) as it does by default. You can use package this way \r\nin your regular dependencies as well to rename a dependency!\r\nKeep in mind that patches are not taken into account in the package \r\nthat’s uploaded when you publish a crate. A crate that depends on your \r\ncrate will use only its own [patch] section (which may be empty), not that of \r\nyour crate!\r\nCR ATES VS. PACKAGES\r\nYou may wonder what the difference between a package and a crate is. \r\nThese two terms are often used interchangeably in informal contexts, but they \r\nalso have specific definitions that vary depending on whether you’re talking \r\nabout the Rust compiler, Cargo, crates.io, or something else. I personally think \r\nof a crate as a Rust module hierarchy starting at a root .rs file (one where you \r\ncan use crate-level attributes like #![feature])—usually something like lib.rs or \r\nmain.rs. In contrast, a package is a collection of crates and metadata, so essentially all that’s described by a Cargo.toml file. That may include a library crate, \r\nmultiple binary crates, some integration test crates, and maybe even multiple \r\nworkspace members that themselves have Cargo.toml files.\r\nIntermediate Rust (Early Access) © 2022 by Jon Gjengset ",
              "node_id": "77"
            },
            "highlight": {
              "content": [
                "local (presumably modified) source\r\nregex = { path = \"/home/jon/regex\" }\r\n# use a modification on a <macro_em>git</macro_em>",
                "branch\r\nserde = { <macro_em>git</macro_em> = \"https://<macro_em>github.com</macro_em>/serde-rs/serde.git\", branch = \"faster\" }\r\n# patch a <macro_em>git</macro_em>",
                "https://<macro_em>github.com</macro_em>/jonhoo/project.git']\r\nproject = { path = \"/home/jon/project\" }\r\nListing 6-6: Overriding"
              ]
            }
          },
          {
            "_index": "emails",
            "_id": "019a1675-844c-7dcc-bd45-109c25b94fa0:019a1675-8467-7cb3-b57d-8c5c45d5b50c",
            "_score": 17.500538,
            "_source": {
              "cc": [
                "hutch@macro.com",
                "review_requested@noreply.github.com"
              ],
              "bcc": [],
              "subject": "[macro-inc/macro-api] fix table name in policy (PR #2425)",
              "message_id": "019a1675-8467-7cb3-b57d-8c5c45d5b50c",
              "entity_id": "019a1675-844c-7dcc-bd45-109c25b94fa0",
              "link_id": "01976c0a-7554-719c-a2fc-d4dcf7e8a8bf",
              "content": "#### You can view, comment on, or merge this pull request online at:\nhttps://github.com/macro-inc/macro-api/pull/2425\n#### Commit Summary\n* 624dc3f fix table name in policy\n#### File Changes\n(1 file)\n* **M** cloud-storage/infra/packages/resources/src/resources/frecency.ts (4)\n#### Patch Links:\n* https://github.com/macro-inc/macro-api/pull/2425.patch\n* https://github.com/macro-inc/macro-api/pull/2425.diff\n—\nReply to this email directly, view it on GitHub, or unsubscribe.\nYou are receiving this because your review was requested.Message ID: <macro-inc/macro-api/pull/2425@github.com>",
              "labels": [
                "github",
                "CATEGORY_UPDATES",
                "UNREAD",
                "IMPORTANT"
              ],
              "sent_at": 1761313387,
              "thread_id": "019a1675-844c-7dcc-bd45-109c25b94fa0",
              "updated_at": 1761313391,
              "sent_at_millis": 1761313387000_i64,
              "sender": "notifications@github.com",
              "user_id": "macro|hutch@macro.com",
              "updated_at_millis": 1761313391000_i64,
              "recipients": [
                "macro-api@noreply.github.com"
              ]
            },
            "highlight": {
              "content": [
                "#### You can view, comment on, or merge this pull request online at:\nhttps://<macro_em>github.com</macro_em>/macro-inc/macro-api",
                "** cloud-storage/infra/packages/resources/src/resources/frecency.ts (4)\n#### Patch Links:\n* https://<macro_em>github.com</macro_em>",
                "/macro-inc/macro-api/pull/2425.patch\n* https://<macro_em>github.com</macro_em>/macro-inc/macro-api/pull/2425.diff\n—\nReply",
                "to this email directly, view it on <macro_em>GitHub</macro_em>, or unsubscribe.",
                "You are receiving this because your review was requested.Message ID: <macro-inc/macro-api/pull/2425@<macro_em>github.com</macro_em>"
              ]
            }
          },
          {
            "_index": "emails",
            "_id": "019a3653-c914-769b-9454-3b70dc2ad966:019a3653-cd3b-7b24-9dd7-9090e7d30f65",
            "_score": 17.168581,
            "_source": {
              "cc": [
                "hutch@macro.com",
                "review_requested@noreply.github.com"
              ],
              "bcc": [],
              "subject": "[macro-inc/macro-api] Fix conn gateway var name (PR #2471)",
              "message_id": "019a3653-cd3b-7b24-9dd7-9090e7d30f65",
              "entity_id": "019a3653-c914-769b-9454-3b70dc2ad966",
              "link_id": "01976c0a-7554-719c-a2fc-d4dcf7e8a8bf",
              "content": "just rename the thing\n#### You can view, comment on, or merge this pull request online at:\nhttps://github.com/macro-inc/macro-api/pull/2471\n#### Commit Summary\n* f3e3ab1 rename env var\n#### File Changes\n(1 file)\n* **M** cloud-storage/infra/stacks/connection-gateway/index.ts (2)\n#### Patch Links:\n* https://github.com/macro-inc/macro-api/pull/2471.patch\n* https://github.com/macro-inc/macro-api/pull/2471.diff\n—\nReply to this email directly, view it on GitHub, or unsubscribe.\nYou are receiving this because your review was requested.Message ID: <macro-inc/macro-api/pull/2471@github.com>",
              "labels": [
                "github",
                "CATEGORY_PERSONAL",
                "UNREAD",
                "IMPORTANT"
              ],
              "sent_at": 1761848050,
              "thread_id": "019a3653-c914-769b-9454-3b70dc2ad966",
              "updated_at": 1761848053,
              "sent_at_millis": 1761848050000_i64,
              "sender": "notifications@github.com",
              "user_id": "macro|hutch@macro.com",
              "updated_at_millis": 1761848053000_i64,
              "recipients": [
                "macro-api@noreply.github.com"
              ]
            },
            "highlight": {
              "content": [
                "just rename the thing\n#### You can view, comment on, or merge this pull request online at:\nhttps://<macro_em>github.com</macro_em>",
                "file)\n* **M** cloud-storage/infra/stacks/connection-gateway/index.ts (2)\n#### Patch Links:\n* https://<macro_em>github.com</macro_em>",
                "/macro-inc/macro-api/pull/2471.patch\n* https://<macro_em>github.com</macro_em>/macro-inc/macro-api/pull/2471.diff\n—\nReply",
                "to this email directly, view it on <macro_em>GitHub</macro_em>, or unsubscribe.",
                "You are receiving this because your review was requested.Message ID: <macro-inc/macro-api/pull/2471@<macro_em>github.com</macro_em>"
              ]
            }
          },
          {
            "_index": "emails",
            "_id": "019a12cf-ed6d-7cbc-b705-a78bbbe1bba0:019a12d7-9a39-7ce4-a407-a737db30bdfd",
            "_score": 17.127216,
            "_source": {
              "cc": [
                "hutch@macro.com",
                "comment@noreply.github.com"
              ],
              "bcc": [],
              "subject": "Re: [macro-inc/macro-api] Update macrodb to use sqlx (PR #2423)",
              "message_id": "019a12d7-9a39-7ce4-a407-a737db30bdfd",
              "entity_id": "019a12cf-ed6d-7cbc-b705-a78bbbe1bba0",
              "link_id": "01976c0a-7554-719c-a2fc-d4dcf7e8a8bf",
              "content": "@evanhutnik commented on this pull request.\nIn .github/workflows/db-client-check.yml:\n> @@ -1,12 +1,12 @@\nname: db client check\non:\npull_request:\n-    branches: 'never'\n-    # branches: 'dev', 'prod'\n-    # paths:\n+    branches:  'never' \nimage.png (view on web)\nsometimes it be your own self\n—\nReply to this email directly, view it on GitHub, or unsubscribe.\nYou are receiving this because you commented.Message ID: <macro-inc/macro-api/pull/2423/review/3372627995@github.com>",
              "labels": [
                "github",
                "CATEGORY_PERSONAL",
                "UNREAD",
                "IMPORTANT"
              ],
              "sent_at": 1761252648,
              "thread_id": "019a12cf-ed6d-7cbc-b705-a78bbbe1bba0",
              "updated_at": 1761252711,
              "sent_at_millis": 1761252648000_i64,
              "sender": "notifications@github.com",
              "user_id": "macro|hutch@macro.com",
              "updated_at_millis": 1761252711000_i64,
              "recipients": [
                "macro-api@noreply.github.com"
              ]
            },
            "highlight": {
              "content": [
                "In .<macro_em>github</macro_em>/workflows/db-client-check.yml:\n> @@ -1,12 +1,12 @@\nname: db client check\non:\npull_request:",
                "' \nimage.png (view on web)\nsometimes it be your own self\n—\nReply to this email directly, view it on <macro_em>GitHub</macro_em>",
                "are receiving this because you commented.Message ID: <macro-inc/macro-api/pull/2423/review/3372627995@<macro_em>github.com</macro_em>"
              ]
            }
          },
          {
            "_index": "emails",
            "_id": "019a3575-3540-7231-8b83-51279a1bf623:019a3575-3541-7c31-9857-5dfea488c4c6",
            "_score": 17.092716,
            "_source": {
              "cc": [
                "hutch@macro.com",
                "review_requested@noreply.github.com"
              ],
              "bcc": [],
              "subject": "[macro-inc/macro-api] Upgrade db version (PR #2466)",
              "message_id": "019a3575-3541-7c31-9857-5dfea488c4c6",
              "entity_id": "019a3575-3540-7231-8b83-51279a1bf623",
              "link_id": "01976c0a-7554-719c-a2fc-d4dcf7e8a8bf",
              "content": "## Summary\nAWS auto updated our dbs from 16.3 to 16.8. Updating pulumi to reflect this.\n## Screenshots, GIFs, and Videos\n## Checklist\n* Included (`MACRO-N`) in the PR title.\n* QA'd\nTests for PR (pick one):\n* N/A\n* 🤖 Automated\n#### You can view, comment on, or merge this pull request online at:\nhttps://github.com/macro-inc/macro-api/pull/2466\n#### Commit Summary\n* 452175c Upgrade db version\n#### File Changes\n(1 file)\n* **M** cloud-storage/infra/packages/resources/src/resources/rds.ts (2)\n#### Patch Links:\n* https://github.com/macro-inc/macro-api/pull/2466.patch\n* https://github.com/macro-inc/macro-api/pull/2466.diff\n—\nReply to this email directly, view it on GitHub, or unsubscribe.\nYou are receiving this because your review was requested.Message ID: <macro-inc/macro-api/pull/2466@github.com>",
              "labels": [
                "github",
                "CATEGORY_UPDATES",
                "UNREAD"
              ],
              "sent_at": 1761833460,
              "thread_id": "019a3575-3540-7231-8b83-51279a1bf623",
              "updated_at": 1761833465,
              "sent_at_millis": 1761833460000_i64,
              "sender": "notifications@github.com",
              "user_id": "macro|hutch@macro.com",
              "updated_at_millis": 1761833465000_i64,
              "recipients": [
                "macro-api@noreply.github.com"
              ]
            },
            "highlight": {
              "content": [
                ":\n* N/A\n* 🤖 Automated\n#### You can view, comment on, or merge this pull request online at:\nhttps://<macro_em>github.com</macro_em>",
                "* **M** cloud-storage/infra/packages/resources/src/resources/rds.ts (2)\n#### Patch Links:\n* https://<macro_em>github.com</macro_em>",
                "/macro-inc/macro-api/pull/2466.patch\n* https://<macro_em>github.com</macro_em>/macro-inc/macro-api/pull/2466.diff\n—\nReply",
                "to this email directly, view it on <macro_em>GitHub</macro_em>, or unsubscribe.",
                "You are receiving this because your review was requested.Message ID: <macro-inc/macro-api/pull/2466@<macro_em>github.com</macro_em>"
              ]
            }
          },
          {
            "_index": "emails",
            "_id": "019a30ae-2a24-78b3-9eef-e3aa7594a1e4:019a30b1-c647-7949-8be2-1ef3f2195790",
            "_score": 17.033447,
            "_source": {
              "cc": [
                "hutch@macro.com",
                "review_requested@noreply.github.com"
              ],
              "bcc": [],
              "subject": "[macro-inc/macro-api] seanaye/add/conn gateway pg frecency (PR #2457)",
              "message_id": "019a30b1-c647-7949-8be2-1ef3f2195790",
              "entity_id": "019a30ae-2a24-78b3-9eef-e3aa7594a1e4",
              "link_id": "01976c0a-7554-719c-a2fc-d4dcf7e8a8bf",
              "content": "## Summary\nThis PR swaps the backing storage layer for frecency in connection gateway from dynamo -> pg\n* **add inbound poller worker**\n* **switch connection gateway to pg frecency**\n* **use secret macro_db connection string**\n## Screenshots, GIFs, and Videos\n## Checklist\n* Included (`MACRO-N`) in the PR title.\n* QA'd\nTests for PR (pick one):\n* N/A\n* 🤖 Automated\n#### You can view, comment on, or merge this pull request online at:\nhttps://github.com/macro-inc/macro-api/pull/2457\n#### Commit Summary\n* 1575c1b add inbound poller worker\n* b51c9a4 switch connection gateway to pg frecency\n* 3c44249 use secret macro_db connection string\n#### File Changes\n(14 files)\n* **M** .github/CODEOWNERS (2)\n* **M** cloud-storage/Cargo.lock (1)\n* **M** cloud-storage/connection_gateway/Cargo.toml (3)\n* **M** cloud-storage/connection_gateway/src/context.rs (9)\n* **M** cloud-storage/connection_gateway/src/main.rs (33)\n* **M** cloud-storage/frecency/Cargo.toml (11)\n* **M** cloud-storage/frecency/src/domain/models.rs (20)\n* **M** cloud-storage/frecency/src/domain/ports.rs (6)\n* **M** cloud-storage/frecency/src/domain/services.rs (39)\n* **M** cloud-storage/frecency/src/inbound.rs (2)\n* **M** cloud-storage/frecency/src/inbound/polling_aggregator.rs (91)\n* **M** cloud-storage/frecency/src/outbound/postgres.rs (3)\n* **M** cloud-storage/infra/stacks/connection-gateway/index.ts (12)\n* **M** cloud-storage/remote_env_var/src/lib.rs (16)\n#### Patch Links:\n* https://github.com/macro-inc/macro-api/pull/2457.patch\n* https://github.com/macro-inc/macro-api/pull/2457.diff\n—\nReply to this email directly, view it on GitHub, or unsubscribe.\nYou are receiving this because your review was requested.Message ID: <macro-inc/macro-api/pull/2457@github.com>",
              "labels": [
                "github",
                "CATEGORY_PERSONAL",
                "UNREAD",
                "IMPORTANT"
              ],
              "sent_at": 1761753544,
              "thread_id": "019a30ae-2a24-78b3-9eef-e3aa7594a1e4",
              "updated_at": 1761753548,
              "sent_at_millis": 1761753544000_i64,
              "sender": "notifications@github.com",
              "user_id": "macro|hutch@macro.com",
              "updated_at_millis": 1761753548000_i64,
              "recipients": [
                "macro-api@noreply.github.com"
              ]
            },
            "highlight": {
              "content": [
                ":\n* N/A\n* 🤖 Automated\n#### You can view, comment on, or merge this pull request online at:\nhttps://<macro_em>github.com</macro_em>",
                "to pg frecency\n* 3c44249 use secret macro_db connection string\n#### File Changes\n(14 files)\n* **M** .<macro_em>github</macro_em>",
                "connection-gateway/index.ts (12)\n* **M** cloud-storage/remote_env_var/src/lib.rs (16)\n#### Patch Links:\n* https://<macro_em>github.com</macro_em>",
                "/macro-inc/macro-api/pull/2457.patch\n* https://<macro_em>github.com</macro_em>/macro-inc/macro-api/pull/2457.diff\n—\nReply",
                "to this email directly, view it on <macro_em>GitHub</macro_em>, or unsubscribe.",
                "You are receiving this because your review was requested.Message ID: <macro-inc/macro-api/pull/2457@<macro_em>github.com</macro_em>"
              ]
            }
          }
        ]
      }
    });

    let _: DefaultSearchResponse<serde_json::Value> = serde_json::from_value(json)?;

    Ok(())
}

#[test]
fn test_build_unified_search_request_content() -> anyhow::Result<()> {
    let entity_id = uuid::Uuid::new_v4();
    let time = Utc::now();

    let unified_search_args = UnifiedSearchArgs {
        search_indices: vec![
            OpenSearchEntityType::Documents,
            OpenSearchEntityType::Emails,
            OpenSearchEntityType::Channels,
            OpenSearchEntityType::Chats,
        ]
        .into_iter()
        .collect(),
        excluded_terms: Vec::new(),
        user_id: "user".to_string(),
        page: 1,
        page_size: 20,
        match_type: "exact".to_string(),

        collapse: true,
        document_search_args: UnifiedDocumentSearchArgs {
            terms: vec!["test".to_string()],
            document_ids: vec!["id1".to_string(), "id2".to_string()],
            ids_only: false,
            ..Default::default()
        },
        email_search_args: UnifiedEmailSearchArgs {
            terms: vec!["test".to_string()],
            inbox_link_ids: vec!["inbox1".to_string()],
            thread_ids: vec!["id1".to_string(), "id2".to_string()],
            link_ids: vec!["id1".to_string(), "id2".to_string()],
            sender: vec!["id1".to_string(), "id2".to_string()],
            cc: vec!["id1".to_string(), "id2".to_string()],
            bcc: vec!["id1".to_string(), "id2".to_string()],
            recipients: vec!["id1".to_string(), "id2".to_string()],
            ..Default::default()
        },
        channel_message_search_args: UnifiedChannelMessageSearchArgs {
            terms: vec!["test".to_string()],
            channel_ids: vec!["id1".to_string(), "id2".to_string()],
            thread_ids: vec!["id1".to_string(), "id2".to_string()],
            mentions: vec!["id1".to_string(), "id2".to_string()],
            sender_ids: vec!["id1".to_string(), "id2".to_string()],
            ..Default::default()
        },
        chat_search_args: UnifiedChatSearchArgs {
            terms: vec!["test".to_string()],
            chat_ids: vec!["id1".to_string(), "id2".to_string()],
            role: vec!["id1".to_string(), "id2".to_string()],
            ids_only: false,
            ..Default::default()
        },
        call_record_search_args: UnifiedCallRecordSearchArgs::default(),
        project_search_args: UnifiedProjectSearchArgs::default(),
        calendar_event_search_args: UnifiedCalendarEventSearchArgs::default(),
        agent_session_search_args: Default::default(),
        cursor: SearchCursorOption::NotDone(Some(SearchMethodCursor::UpdatedAt {
            entity_id,
            updated_at: time,
            hit_id: None,
        })),
    };

    let result = build_unified_search_request(&unified_search_args)?;

    // Documents and chats are join-shape (has_child); compute their
    // sub-queries from the builders rather than inlining the has_child
    // JSON. Emails and channels are flat and stay inline below.
    let doc_query_builder =
        DocumentQueryBuilder::from(DocumentSearchArgs::from(unified_search_args.clone()));
    let doc_should = {
        let mut builder = doc_query_builder.build_bool_query()?;
        builder.filter(entity_name_clause(&OpenSearchEntityType::Documents));
        QueryType::from(builder.build()).to_json()
    };
    let chat_query_builder =
        ChatQueryBuilder::from(ChatSearchArgs::from(unified_search_args.clone()));
    let chat_should = {
        let mut builder = chat_query_builder.build_bool_query()?;
        builder.filter(entity_name_clause(&OpenSearchEntityType::Chats));
        QueryType::from(builder.build()).to_json()
    };

    let expected = serde_json::json!({
      "collapse": {
        "field": "entity_id"
      },
      "highlight": {
        "fields": {
          "content": { "number_of_fragments": 1, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "links": { "number_of_fragments": 1, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "document_name": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "name": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "source_names": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "subject": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "sender": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "sender_name": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "recipients": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "recipient_names": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "cc": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "cc_names": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "bcc": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "bcc_names": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" }
        },
        "require_field_match": true,
        "max_analyzer_offset": 999999
      },
      "query": {
        "bool": {
          "minimum_should_match": 1,
          "should": [
            doc_should,
            {
              "bool": {
                "filter": [
                  {
                    "bool": {
                      "minimum_should_match": 1,
                      "should": [
                        {
                          "terms": {
                            "entity_id": ["id1", "id2"]
                          }
                        },
                        {
                          "terms": {
                            "link_id": ["inbox1"]
                          }
                        }
                      ]
                    }
                  },
                  {
                    "term": {
                      "_index": "emails"
                    }
                  },
                  {
                    "terms": {
                      "link_id": ["id1", "id2"]
                    }
                  },
                  {
                    "bool": {
                      "minimum_should_match": 1,
                      "should": [
                        {
                          "wildcard": {
                            "sender": {
                              "case_insensitive": true,
                              "value": "*id1*"
                            }
                          }
                        },
                        {
                          "wildcard": {
                            "sender": {
                              "case_insensitive": true,
                              "value": "*id2*"
                            }
                          }
                        }
                      ]
                    }
                  },
                  {
                    "bool": {
                      "minimum_should_match": 1,
                      "should": [
                        {
                          "wildcard": {
                            "cc": {
                              "case_insensitive": true,
                              "value": "*id1*"
                            }
                          }
                        },
                        {
                          "wildcard": {
                            "cc": {
                              "case_insensitive": true,
                              "value": "*id2*"
                            }
                          }
                        }
                      ]
                    }
                  },
                  {
                    "bool": {
                      "minimum_should_match": 1,
                      "should": [
                        {
                          "wildcard": {
                            "bcc": {
                              "case_insensitive": true,
                              "value": "*id1*"
                            }
                          }
                        },
                        {
                          "wildcard": {
                            "bcc": {
                              "case_insensitive": true,
                              "value": "*id2*"
                            }
                          }
                        }
                      ]
                    }
                  },
                  {
                    "bool": {
                      "minimum_should_match": 1,
                      "should": [
                        {
                          "wildcard": {
                            "recipients": {
                              "case_insensitive": true,
                              "value": "*id1*"
                            }
                          }
                        },
                        {
                          "wildcard": {
                            "recipients": {
                              "case_insensitive": true,
                              "value": "*id2*"
                            }
                          }
                        }
                      ]
                    }
                  },
                  {
                    "bool": {
                      "filter": [{ "term": { "_index": "emails" } }],
                      "_name": "emails"
                    }
                  }
                ],
                "must": [
                  {
                    "bool": {
                      "minimum_should_match": 1,
                      "should": [
                        {
                          "simple_query_string": {
                            "default_operator": "AND",
                            "fields": ["sender", "reply_to", "recipients", "cc", "bcc"],
                            "query": "(test | test@*)"
                          }
                        },
                        {
                          "simple_query_string": {
                            "default_operator": "AND",
                            "fields": ["sender.parts", "reply_to.parts", "recipients.parts", "cc.parts", "bcc.parts"],
                            "query": "(test)"
                          }
                        },
                        {
                          "simple_query_string": {
                            "default_operator": "AND",
                            "fields": ["subject", "content", "sender_name", "recipient_names", "cc_names", "bcc_names"],
                            "query": "(test)"
                          }
                        }
                      ]
                    }
                  }
                ]
              }
            },
            {
              "bool": {
                "filter": [
                  {
                    "terms": {
                      "entity_id": ["id1", "id2"]
                    }
                  },
                  {
                    "term": {
                      "_index": "channels"
                    }
                  },
                  {
                    "terms": {
                      "thread_id": ["id1", "id2"]
                    }
                  },
                  {
                    "terms": {
                      "mentions": ["id1", "id2"]
                    }
                  },
                  {
                    "terms": {
                      "sender_id": ["id1", "id2"]
                    }
                  },
                  {
                    "bool": {
                      "filter": [{ "term": { "_index": "channels" } }],
                      "_name": "channels"
                    }
                  }
                ],
                "must": [
                  {
                    "bool": {
                      "minimum_should_match": 1,
                      "should": [
                        {
                          "bool": {"minimum_should_match": 1, "should": [
                            {"match_phrase": {"content": "test"}},
                            {"match_phrase": {"imported_author": "test"}},
                            {"match_phrase": {"links": "test"}}
                          ]}
                        }
                      ]
                    }
                  }
                ]
              }
            },
            chat_should
          ]
        }
      },
      "search_after": [time.timestamp_millis(), entity_id.to_string(), MISSING_HIT_ID],
      "size": 21,
      "sort": updated_at_sort().iter().map(|s| s.to_json()).collect::<Vec<_>>(),
    });

    assert_eq!(result.to_json(), expected);

    let unified_search_args = UnifiedSearchArgs {
        search_indices: vec![
            OpenSearchEntityType::Documents,
            OpenSearchEntityType::Emails,
            OpenSearchEntityType::Channels,
            OpenSearchEntityType::Chats,
        ]
        .into_iter()
        .collect(),
        excluded_terms: Vec::new(),
        user_id: "user".to_string(),
        page: 1,
        page_size: 20,
        match_type: "exact".to_string(),

        collapse: true,
        document_search_args: UnifiedDocumentSearchArgs {
            terms: vec!["test".to_string()],
            document_ids: vec!["id1".to_string(), "id2".to_string()],
            ids_only: false,
            ..Default::default()
        },
        email_search_args: UnifiedEmailSearchArgs {
            terms: vec!["test".to_string()],
            inbox_link_ids: vec!["inbox1".to_string()],
            thread_ids: vec!["id1".to_string(), "id2".to_string()],
            link_ids: vec!["id1".to_string(), "id2".to_string()],
            sender: vec!["id1".to_string(), "id2".to_string()],
            cc: vec!["id1".to_string(), "id2".to_string()],
            bcc: vec!["id1".to_string(), "id2".to_string()],
            recipients: vec!["id1".to_string(), "id2".to_string()],
            ..Default::default()
        },
        channel_message_search_args: UnifiedChannelMessageSearchArgs {
            terms: vec!["test".to_string()],
            channel_ids: vec!["id1".to_string(), "id2".to_string()],
            thread_ids: vec!["id1".to_string(), "id2".to_string()],
            mentions: vec!["id1".to_string(), "id2".to_string()],
            sender_ids: vec!["id1".to_string(), "id2".to_string()],
            ..Default::default()
        },
        chat_search_args: UnifiedChatSearchArgs {
            terms: vec!["test".to_string()],
            chat_ids: vec!["id1".to_string(), "id2".to_string()],
            role: vec!["id1".to_string(), "id2".to_string()],
            ids_only: false,
            ..Default::default()
        },
        call_record_search_args: UnifiedCallRecordSearchArgs::default(),
        project_search_args: UnifiedProjectSearchArgs::default(),
        calendar_event_search_args: UnifiedCalendarEventSearchArgs::default(),
        agent_session_search_args: Default::default(),
        cursor: SearchCursorOption::NotDone(Some(SearchMethodCursor::UpdatedAt {
            entity_id,
            updated_at: time,
            hit_id: None,
        })),
    };

    let result = build_unified_search_request(&unified_search_args)?;

    assert_eq!(result.to_json(), expected);

    Ok(())
}

#[test]
fn test_build_unified_search_request_single_index() -> anyhow::Result<()> {
    let unified_search_args = UnifiedSearchArgs {
        search_indices: vec![OpenSearchEntityType::Documents].into_iter().collect(),
        user_id: "user".to_string(),
        page: 1,
        page_size: 20,
        match_type: "exact".to_string(),

        collapse: true,
        document_search_args: UnifiedDocumentSearchArgs {
            terms: vec!["test".to_string()],
            document_ids: vec!["id1".to_string(), "id2".to_string()],
            ids_only: false,
            ..Default::default()
        },
        ..Default::default()
    };

    let result = build_unified_search_request(&unified_search_args)?;

    // Documents are join-shape (has_child); compute the sub-query from the
    // builder rather than inlining the has_child JSON.
    let doc_query_builder =
        DocumentQueryBuilder::from(DocumentSearchArgs::from(unified_search_args.clone()));
    let doc_should = {
        let mut builder = doc_query_builder.build_bool_query()?;
        builder.filter(entity_name_clause(&OpenSearchEntityType::Documents));
        QueryType::from(builder.build()).to_json()
    };

    let expected = serde_json::json!(
          {
      "collapse": {
        "field": "entity_id"
      },
      "highlight": {
        "fields": {
          "content": { "number_of_fragments": 1, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "links": { "number_of_fragments": 1, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "document_name": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "name": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "source_names": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "subject": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "sender": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "sender_name": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "recipients": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "recipient_names": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "cc": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "cc_names": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "bcc": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" },
          "bcc_names": { "number_of_fragments": 0, "post_tags": ["</macro_em>"], "pre_tags": ["<macro_em>"], "type": "plain" }
        },
        "require_field_match": true,
        "max_analyzer_offset": 999999
      },
      "query": {
        "bool": {
          "minimum_should_match": 1,
          "should": [
            doc_should
          ]
        }
      },
      "size": 21,
      "sort": updated_at_sort().iter().map(|s| s.to_json()).collect::<Vec<_>>(),
    });

    assert_eq!(result.to_json(), expected);

    Ok(())
}

#[test]
fn test_build_unified_search_request_carries_the_email_attachment_filter() -> anyhow::Result<()> {
    let unified_search_args = UnifiedSearchArgs {
        search_indices: vec![OpenSearchEntityType::Documents].into_iter().collect(),
        user_id: "user".to_string(),
        page: 1,
        page_size: 20,
        match_type: "exact".to_string(),
        document_search_args: UnifiedDocumentSearchArgs {
            terms: vec!["test".to_string()],
            is_email_attachment: Some(false),
            ..Default::default()
        },
        ..Default::default()
    };

    let json = build_unified_search_request(&unified_search_args)?.to_json();

    assert_eq!(
        json["query"]["bool"]["should"][0]["bool"]["must_not"],
        serde_json::json!([{"term": {"is_email_attachment": true}}])
    );

    Ok(())
}

#[test]
fn test_build_unified_search_request_empty_indices() -> anyhow::Result<()> {
    let unified_search_args = UnifiedSearchArgs {
        search_indices: vec![].into_iter().collect(),
        ..Default::default()
    };

    let err = build_unified_search_request(&unified_search_args).unwrap_err();

    assert_eq!(err, OpensearchClientError::EmptySearchIndices);

    Ok(())
}

#[test]
fn test_thread_sort_is_thread_id_then_message_id_field_sorts() {
    use crate::search::builder::thread_sort;
    let json: Vec<serde_json::Value> = thread_sort().iter().map(|s| s.to_json()).collect();

    assert_eq!(json.len(), 2);
    assert_eq!(json[0]["thread_id"]["order"], "desc");
    assert_eq!(json[0]["thread_id"]["unmapped_type"], "keyword");
    assert_eq!(json[1]["message_id"]["order"], "desc");
    assert_eq!(json[1]["message_id"]["unmapped_type"], "keyword");
}

/// A join-shape parent document whose content matched on `chunk_count` chunks,
/// shaped like the `inner_hits` block OpenSearch returns for a `has_child`
/// content query.
fn doc_hit_with_chunks(
    entity_id: uuid::Uuid,
    updated_at_millis: i64,
    chunk_count: usize,
) -> Hit<serde_json::Value> {
    let chunks: Vec<serde_json::Value> = (0..chunk_count)
        .map(|i| {
            serde_json::json!({
                "_id": format!("{entity_id}-chunk-{i}"),
                "_score": 1.0,
                "_source": { "node_id": format!("node-{i}"), "raw_content": "match" },
                "highlight": { "content": ["<macro_em>match</macro_em>"] },
            })
        })
        .collect();

    Hit {
        index: "documents_v2".to_string(),
        matched_queries: vec!["documents".to_string()],
        score: Some(1.0),
        source: serde_json::json!({
            "entity_id": entity_id,
            "document_name": "Doc",
            "owner_id": "alice",
            "file_type": "md",
            "updated_at_millis": updated_at_millis,
        }),
        highlight: None,
        inner_hits: Some(serde_json::json!({ "term_0": { "hits": { "hits": chunks } } })),
    }
}

#[test]
fn paginate_counts_parent_entities_not_inner_hits() {
    // Two documents, each matched on many content chunks. The expanded hit count
    // far exceeds page_size, but there are only two entities — the page is not
    // full, so no spurious "more" cursor is minted and every chunk is returned.
    let d1 = "00000000-0000-0000-0000-000000000001"
        .parse::<uuid::Uuid>()
        .unwrap();
    let d2 = "00000000-0000-0000-0000-000000000002"
        .parse::<uuid::Uuid>()
        .unwrap();
    let hits = vec![
        doc_hit_with_chunks(d1, 1_779_000_100_000, 30),
        doc_hit_with_chunks(d2, 1_779_000_050_000, 30),
    ];

    let (results, cursor) = paginate_unified_hits(hits, 10);

    assert_eq!(
        results.len(),
        60,
        "all chunks of both documents are returned"
    );
    assert!(
        cursor.is_done(),
        "two entities under a page_size of 10 must not report more results, got {cursor:?}"
    );
}

#[test]
fn paginate_has_more_when_parent_count_exceeds_page_size() {
    // page_size + 1 distinct documents: the extra one signals more, is dropped
    // before expansion, and the cursor anchors on the last *included* document.
    let d1 = "00000000-0000-0000-0000-000000000001"
        .parse::<uuid::Uuid>()
        .unwrap();
    let d2 = "00000000-0000-0000-0000-000000000002"
        .parse::<uuid::Uuid>()
        .unwrap();
    let d3 = "00000000-0000-0000-0000-000000000003"
        .parse::<uuid::Uuid>()
        .unwrap();
    let hits = vec![
        doc_hit_with_chunks(d1, 1_779_000_300_000, 5),
        doc_hit_with_chunks(d2, 1_779_000_200_000, 5),
        doc_hit_with_chunks(d3, 1_779_000_100_000, 5),
    ];

    let (results, cursor) = paginate_unified_hits(hits, 2);

    assert_eq!(
        results.len(),
        10,
        "only the two included docs' chunks remain"
    );
    assert!(
        results
            .iter()
            .all(|h| h.entity_id == d1 || h.entity_id == d2),
        "the third document must be dropped entirely, not partially"
    );
    match cursor {
        SearchCursorOption::NotDone(Some(c)) => {
            let (id, _) = c.as_updated_at().expect("UpdatedAt cursor");
            assert_eq!(id, d2, "cursor anchors on the last included entity");
        }
        _ => panic!("expected NotDone cursor, got {cursor:?}"),
    }
}

#[test]
fn paginate_page_size_zero_terminates() {
    // page_size 0 passes request validation, and the query fetches size(1) so a
    // hit can return. The page is empty (take(0)) with no anchor, so the cursor
    // must be Done — a NotDone here would loop the caller on empty pages.
    let d1 = "00000000-0000-0000-0000-000000000001"
        .parse::<uuid::Uuid>()
        .unwrap();
    let hits = vec![doc_hit_with_chunks(d1, 1_779_000_100_000, 5)];

    let (results, cursor) = paginate_unified_hits(hits, 0);

    assert!(results.is_empty(), "page_size 0 yields no results");
    assert!(
        cursor.is_done(),
        "no anchor to resume from must terminate, not loop, got {cursor:?}"
    );
}

#[test]
fn calendar_source_routes_by_matched_clause_not_shape() -> anyhow::Result<()> {
    // A calendar doc's entity_id + name + owner_id is exactly ProjectIndex's
    // required set, so nothing in the _source distinguishes the two. The clause
    // the hit matched does. Feeding the identical body under two clause names
    // must produce two different variants.
    let source = serde_json::json!({
        "entity_id": "0197a863-0000-7000-8000-0000000000c1",
        "name": "Standup",
        "owner_id": "macro|user@user.com",
        "source_link_id": "0197a863-0000-7000-8000-0000000000c2",
        "ical_uid": "abc123@google.com",
        "status": "confirmed",
        "is_recurring": true,
        "starts_at_millis": 1783000000000_i64,
        "updated_at_millis": 1783000000000_i64
    });

    assert!(matches!(
        UnifiedSearchIndex::from_matched(&["calendar_events".to_string()], source.clone())?,
        UnifiedSearchIndex::CalendarEvent(_)
    ));
    assert!(
        matches!(
            UnifiedSearchIndex::from_matched(&["projects".to_string()], source)?,
            UnifiedSearchIndex::Project(_)
        ),
        "the same body under a different clause must resolve to that clause's shape"
    );
    Ok(())
}

#[test]
fn an_unknown_clause_is_rejected_not_guessed() {
    let source = serde_json::json!({
        "entity_id": "0197a863-0000-7000-8000-0000000000c1",
        "name": "Something",
        "owner_id": "macro|user@user.com"
    });
    assert!(
        UnifiedSearchIndex::from_matched(&["reminders".to_string()], source.clone()).is_err(),
        "a hit matching no known entity clause must not be filed as some other entity"
    );
    assert!(
        UnifiedSearchIndex::from_matched(&[], source).is_err(),
        "a hit that reported no clause names at all has no discriminator"
    );
}

#[test]
fn calendar_hit_carries_its_title_highlight() -> anyhow::Result<()> {
    // The highlight only arrives because the indexed title field is `name`,
    // which is in the unified request's fixed highlight field list.
    let hits = vec![Hit {
        index: "calendar_events_v1".to_string(),
        matched_queries: vec!["calendar_events".to_string()],
        score: Some(3.1),
        source: serde_json::json!({
            "entity_id": "0197a863-0000-7000-8000-0000000000c1",
            "name": "Standup",
            "owner_id": "macro|user@user.com",
            "source_link_id": "0197a863-0000-7000-8000-0000000000c2",
            "ical_uid": "abc123@google.com",
            "updated_at_millis": 1783000000000_i64
        }),
        highlight: Some(std::collections::HashMap::from([(
            "name".to_string(),
            vec!["<macro_em>Standup</macro_em>".to_string()],
        )])),
        inner_hits: None,
    }];

    let (hits, _) = paginate_unified_hits(hits, 10);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].entity_type, SearchEntityType::CalendarEvents);
    assert_eq!(
        hits[0].highlight.name.as_deref(),
        Some("<macro_em>Standup</macro_em>")
    );
    Ok(())
}

#[test]
fn an_unplaceable_hit_is_dropped_without_failing_the_page() {
    // One good hit, one from an index we do not know. The page survives.
    let good = Hit {
        index: "projects_v1".to_string(),
        matched_queries: vec!["projects".to_string()],
        score: Some(1.0),
        source: serde_json::json!({
            "entity_id": "0197a863-0000-7000-8000-000000000001",
            "name": "Mobile Redesign",
            "owner_id": "macro|user@user.com",
            "updated_at_millis": 1783000000000_i64
        }),
        highlight: None,
        inner_hits: None,
    };
    let unplaceable = Hit {
        index: "reminders_v1".to_string(),
        matched_queries: vec!["reminders".to_string()],
        score: Some(1.0),
        source: serde_json::json!({ "entity_id": "0197a863-0000-7000-8000-000000000009" }),
        highlight: None,
        inner_hits: None,
    };

    let (hits, _) = paginate_unified_hits(vec![good, unplaceable], 10);
    assert_eq!(hits.len(), 1, "the unplaceable hit is dropped, not fatal");
    assert_eq!(hits[0].entity_type, SearchEntityType::Projects);
}

/// A response mixing every entity type, the way a search across all indices
/// actually comes back. Each hit must land on its own type — this is the case
/// the untagged enum could get wrong and the reason dispatch is explicit.
#[test]
fn a_mixed_response_routes_every_entity_to_its_own_type() -> anyhow::Result<()> {
    fn hit(index: &str, matched: &str, source: serde_json::Value) -> Hit<serde_json::Value> {
        Hit {
            index: index.to_string(),
            matched_queries: vec![matched.to_string()],
            score: Some(1.0),
            source,
            highlight: None,
            inner_hits: None,
        }
    }

    let id = |n: u8| format!("0197a863-0000-7000-8000-0000000000{n:02}");

    let hits = vec![
        hit(
            "channels_v2",
            "channels",
            serde_json::json!({
                "entity_id": id(1), "channel_type": "standard", "org_id": null,
                "message_id": id(2), "thread_id": id(2), "sender_id": "macro|a",
                "mentions": [], "updated_at_millis": 1_783_000_000_000_i64
            }),
        ),
        hit(
            "documents_v2",
            "documents",
            serde_json::json!({
                "entity_id": id(3), "document_name": "Spec", "owner_id": "macro|a",
                "file_type": "md", "updated_at_millis": 1_783_000_000_001_i64
            }),
        ),
        hit(
            "chats_v2",
            "chats",
            serde_json::json!({
                "entity_id": id(4), "user_id": "macro|a", "title": "Chat",
                "updated_at_millis": 1_783_000_000_002_i64
            }),
        ),
        hit(
            "emails_v2",
            "emails",
            serde_json::json!({
                "entity_id": id(5), "message_id": id(6), "sender": "a@x.com",
                "recipients": ["b@x.com"], "cc": [], "bcc": [], "labels": [],
                "link_id": id(7), "user_id": "macro|a", "subject": "Hi",
                "sent_at_millis": 1_783_000_000_003_i64
            }),
        ),
        hit(
            "call_records_v2",
            "call_records",
            serde_json::json!({
                "entity_id": id(8), "channel_id": id(9), "participant_ids": [],
                "name": "Standup call", "started_at_millis": 1_783_000_000_004_i64
            }),
        ),
        hit(
            "projects_v1",
            "projects",
            serde_json::json!({
                "entity_id": id(10), "name": "Redesign", "owner_id": "macro|a",
                "updated_at_millis": 1_783_000_000_005_i64
            }),
        ),
        hit(
            "calendar_events_v1",
            "calendar_events",
            serde_json::json!({
                "entity_id": id(11), "name": "Standup", "owner_id": "macro|a",
                "source_link_id": id(12), "ical_uid": "abc@google.com",
                "updated_at_millis": 1_783_000_000_006_i64
            }),
        ),
    ];

    let (results, _) = paginate_unified_hits(hits, 50);

    // Every hit survived: none was dropped as unplaceable.
    assert_eq!(results.len(), 7, "got {results:?}");

    let by_id: std::collections::HashMap<uuid::Uuid, SearchEntityType> = results
        .iter()
        .map(|hit| (hit.entity_id, hit.entity_type.clone()))
        .collect();
    for (n, expected) in [
        (1u8, SearchEntityType::Channels),
        (3, SearchEntityType::Documents),
        (4, SearchEntityType::Chats),
        (5, SearchEntityType::Emails),
        (8, SearchEntityType::CallRecords),
        (10, SearchEntityType::Projects),
        (11, SearchEntityType::CalendarEvents),
    ] {
        let entity_id = id(n).parse::<uuid::Uuid>()?;
        assert_eq!(
            by_id.get(&entity_id),
            Some(&expected),
            "entity {n} routed to the wrong type"
        );
    }

    // The downstream split must bucket them the same way.
    let split = results.into_iter().split_search_response();
    assert_eq!(split.channel_message.len(), 1);
    assert_eq!(split.document.len(), 1);
    assert_eq!(split.chat.len(), 1);
    assert_eq!(split.email.len(), 1);
    assert_eq!(split.call_record.len(), 1);
    assert_eq!(split.project.len(), 1);
    assert_eq!(split.calendar_event.len(), 1);
    Ok(())
}

/// Searching every index must name every clause, or a hit from an unnamed one
/// would come back with no discriminator and be dropped. The name sits on a
/// filter on the entity's own index and nowhere else: OpenSearch rewrites every
/// named clause again in the fetch phase, and a named clause holding the search
/// reruns each of its `has_child` joins there.
#[test]
fn every_searched_index_is_named_by_a_filter_on_its_own_index() -> anyhow::Result<()> {
    use strum::IntoEnumIterator as _;

    let args = UnifiedSearchArgs {
        search_indices: OpenSearchEntityType::iter().collect(),
        agent_session_search_args: crate::search::agent_sessions::AgentSessionSearchArgs {
            terms: vec!["test".into()],
            session_ids: vec![uuid::Uuid::from_u128(1).to_string()],
            ..Default::default()
        },
        user_id: "user".to_string(),
        page_size: 10,
        match_type: "exact".to_string(),
        document_search_args: UnifiedDocumentSearchArgs {
            terms: vec!["test".to_string()],
            ..Default::default()
        },
        email_search_args: UnifiedEmailSearchArgs {
            terms: vec!["test".to_string()],
            ..Default::default()
        },
        channel_message_search_args: UnifiedChannelMessageSearchArgs {
            terms: vec!["test".to_string()],
            channel_ids: vec!["c1".to_string()],
            ..Default::default()
        },
        chat_search_args: UnifiedChatSearchArgs {
            terms: vec!["test".to_string()],
            ..Default::default()
        },
        call_record_search_args: UnifiedCallRecordSearchArgs {
            terms: vec!["test".to_string()],
            call_ids: vec!["r1".to_string()],
            ids_only: true,
            ..Default::default()
        },
        project_search_args: UnifiedProjectSearchArgs {
            terms: vec!["test".to_string()],
            ..Default::default()
        },
        calendar_event_search_args: UnifiedCalendarEventSearchArgs {
            terms: vec!["test".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let json = build_unified_search_request(&args)?.to_json();
    let should = json["query"]["bool"]["should"]
        .as_array()
        .expect("a should clause per searched index");

    fn named_clauses(value: &serde_json::Value, found: &mut Vec<serde_json::Value>) {
        match value {
            serde_json::Value::Object(fields) => {
                if fields.contains_key("_name") {
                    found.push(value.clone());
                }
                for field in fields.values() {
                    named_clauses(field, found);
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    named_clauses(item, found);
                }
            }
            _ => {}
        }
    }

    let mut names = std::collections::HashSet::new();
    for clause in should {
        let mut named = Vec::new();
        named_clauses(clause, &mut named);
        let [name_clause] = named.as_slice() else {
            panic!("an entity clause must name exactly one clause, named {named:?}");
        };
        let name = name_clause["_name"]
            .as_str()
            .expect("a clause name is a string");
        let entity: OpenSearchEntityType = name.parse()?;
        assert_eq!(
            name_clause,
            &serde_json::json!({
                "filter": [{ "term": { "_index": entity.index_name() } }],
                "_name": name,
            }),
            "{name} must be named by a filter on its own index"
        );
        let own_filters = clause["bool"]["filter"]
            .as_array()
            .expect("an entity clause filters");
        assert!(
            own_filters.contains(&serde_json::json!({ "bool": name_clause })),
            "{name} must sit in the filter of the clause it names"
        );
        assert!(
            own_filters.contains(&serde_json::json!({ "term": { "_index": entity.index_name() } })),
            "{name} must name the clause that searches {}",
            entity.index_name()
        );
        names.insert(entity.query_name());
    }

    for entity in OpenSearchEntityType::iter() {
        assert!(
            names.contains(entity.query_name()),
            "{} contributed an unnamed clause; its hits would be undispatchable",
            entity.query_name()
        );
    }
    assert_eq!(
        names.len(),
        should.len(),
        "every should clause must be named, got {names:?} across {} clauses",
        should.len()
    );
    Ok(())
}

#[test]
fn project_hit_deserializes_and_converts() -> anyhow::Result<()> {
    // A project doc as the flat projects index returns it, parsed the way the
    // client parses a real response: raw `_source`, then dispatched on
    // `_index`.
    let json = serde_json::json!({
      "took": 3,
      "timed_out": false,
      "_shards": { "total": 3, "successful": 3, "skipped": 0, "failed": 0 },
      "hits": {
        "total": { "value": 1, "relation": "eq" },
        "max_score": 4.2,
        "hits": [
          {
            "_index": "projects_v1",
            "_id": "0197a863-0000-7000-8000-000000000001",
            "_score": 4.2,
            "_source": {
              "entity_id": "0197a863-0000-7000-8000-000000000001",
              "name": "Mobile Redesign",
              "owner_id": "macro|user@user.com",
              "parent_project_id": "0197a863-0000-7000-8000-000000000002",
              "created_at_millis": 1770000000000_i64,
              "updated_at_millis": 1783000000000_i64,
              "properties": [
                { "definition_id": "0197a863-0000-7000-8000-00000000000a", "values": ["opt-1"] }
              ]
            },
            "matched_queries": ["projects"],
            "highlight": {
              "name": ["<macro_em>Mobile</macro_em> Redesign"]
            }
          }
        ]
      }
    });

    let result: DefaultSearchResponse<serde_json::Value> = serde_json::from_value(json)?;
    assert_eq!(result.hits.hits.len(), 1);
    assert!(matches!(
        UnifiedSearchIndex::from_matched(
            &result.hits.hits[0].matched_queries,
            result.hits.hits[0].source.clone()
        )?,
        UnifiedSearchIndex::Project(_)
    ));

    let (hits, cursor) = paginate_unified_hits(result.hits.hits, 10);
    assert_eq!(hits.len(), 1);
    let hit = &hits[0];
    assert_eq!(hit.entity_type, SearchEntityType::Projects);
    assert_eq!(
        hit.entity_id,
        "0197a863-0000-7000-8000-000000000001".parse::<uuid::Uuid>()?
    );
    assert_eq!(
        hit.highlight.name.as_deref(),
        Some("<macro_em>Mobile</macro_em> Redesign")
    );
    assert!(hit.goto.is_none());
    assert_eq!(
        hit.updated_at,
        chrono::DateTime::from_timestamp(1_783_000_000, 0)
    );
    assert!(cursor.is_done());

    Ok(())
}

#[test]
fn a_one_character_query_is_a_whole_word_in_content_and_a_capped_prefix_in_names()
-> anyhow::Result<()> {
    let args = UnifiedSearchArgs {
        search_indices: HashSet::from([
            OpenSearchEntityType::Documents,
            OpenSearchEntityType::Emails,
        ]),
        user_id: "user".to_string(),
        page_size: 10,
        match_type: "partial".to_string(),
        document_search_args: UnifiedDocumentSearchArgs {
            terms: vec!["a".to_string()],
            mode: DocumentSearchMode::NameContent,
            ..Default::default()
        },
        email_search_args: UnifiedEmailSearchArgs {
            terms: vec!["a".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let request = serde_json::to_string(&build_unified_search_request(&args)?.to_json())?;

    assert!(request.contains(r#""query":{"match_phrase":{"content":"a"}}"#));
    assert!(request.contains(
        r#"{"match_phrase_prefix":{"document_name":{"query":"a","max_expansions":256}}}"#
    ));
    assert!(request.contains(r#"{"query":"(a)","fields":["subject""#));
    assert!(!request.contains(r#""match_phrase_prefix":{"content""#));
    Ok(())
}

#[tokio::test]
async fn a_unified_search_asks_for_its_phase_timings_and_tolerates_missing_indices() {
    let (url, server) = crate::test_support::serve_once(
        "200 OK",
        r#"{"took":12,"timed_out":false,"_shards":{"total":6,"successful":6,"skipped":0,"failed":0},"hits":{"total":{"value":0,"relation":"eq"},"max_score":null,"hits":[]},"phase_took":{"dfs_pre_query":0,"query":9,"fetch":2,"dfs_query":0,"expand":0,"can_match":0}}"#,
    );
    let client = crate::OpensearchClient::new(url, String::new(), String::new()).unwrap();
    let args = UnifiedSearchArgs {
        search_indices: HashSet::from([OpenSearchEntityType::Projects]),
        user_id: "macro|viewer@example.com".to_string(),
        page_size: 10,
        match_type: "partial".to_string(),
        cursor: SearchCursorOption::NotDone(None),
        project_search_args: UnifiedProjectSearchArgs {
            terms: vec!["roadmap".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let (hits, cursor) = client.search_unified(args).await.unwrap();
    let (request_line, _) = server.join().unwrap();

    assert_eq!(
        request_line.trim_end(),
        "POST /projects/_search?ignore_unavailable=true&phase_took=true HTTP/1.1"
    );
    assert!(hits.is_empty());
    assert!(matches!(cursor, SearchCursorOption::Done));
}

#[test]
fn every_index_leaves_out_what_a_left_out_term_matches() -> anyhow::Result<()> {
    let terms = vec!["budget".to_string()];
    let args = UnifiedSearchArgs {
        search_indices: [
            OpenSearchEntityType::AgentSessions,
            OpenSearchEntityType::Documents,
            OpenSearchEntityType::Emails,
            OpenSearchEntityType::Channels,
            OpenSearchEntityType::Chats,
            OpenSearchEntityType::CallRecords,
            OpenSearchEntityType::Projects,
            OpenSearchEntityType::CalendarEvents,
        ]
        .into_iter()
        .collect(),
        excluded_terms: vec!["draft".to_string()],
        user_id: "macro|ana@example.com".to_string(),
        page_size: 20,
        match_type: "partial".to_string(),
        agent_session_search_args: crate::search::agent_sessions::AgentSessionSearchArgs {
            terms: terms.clone(),
            session_ids: vec!["session-1".to_string()],
            mode: crate::search::agent_sessions::AgentSessionSearchMode::NameContent,
        },
        document_search_args: UnifiedDocumentSearchArgs {
            terms: terms.clone(),
            mode: DocumentSearchMode::NameContent,
            ..Default::default()
        },
        email_search_args: UnifiedEmailSearchArgs {
            terms: terms.clone(),
            inbox_link_ids: vec!["link-1".to_string()],
            ..Default::default()
        },
        channel_message_search_args: UnifiedChannelMessageSearchArgs {
            terms: terms.clone(),
            channel_ids: vec!["channel-1".to_string()],
            ..Default::default()
        },
        chat_search_args: UnifiedChatSearchArgs {
            terms: terms.clone(),
            ..Default::default()
        },
        call_record_search_args: UnifiedCallRecordSearchArgs {
            terms: terms.clone(),
            call_ids: vec!["call-1".to_string()],
            ids_only: true,
            mode: CallRecordSearchMode::NameContent,
            ..Default::default()
        },
        project_search_args: UnifiedProjectSearchArgs {
            terms: terms.clone(),
            ..Default::default()
        },
        calendar_event_search_args: UnifiedCalendarEventSearchArgs {
            terms,
            ..Default::default()
        },
        ..Default::default()
    };

    let json = build_unified_search_request(&args)?.to_json();

    let clauses = json["query"]["bool"]["should"]
        .as_array()
        .expect("one clause per index");
    assert_eq!(clauses.len(), 8);
    for clause in clauses {
        let name = &clause["bool"]["_name"];
        let left_out = clause["bool"]["must_not"].to_string();
        assert!(
            left_out.contains("draft"),
            "{name} must leave out what `draft` matches: {left_out}"
        );
        let searched = clause["bool"]["must"].to_string() + &clause["bool"]["should"].to_string();
        assert!(
            !searched.contains("draft"),
            "{name} must not search for `draft`: {searched}"
        );
    }
    Ok(())
}

#[test]
fn a_sender_with_no_word_lists_their_messages_in_the_callers_channels() -> anyhow::Result<()> {
    let args = UnifiedSearchArgs {
        search_indices: vec![OpenSearchEntityType::Channels].into_iter().collect(),
        user_id: "user".to_string(),
        page_size: 20,
        match_type: "partial".to_string(),
        channel_message_search_args: UnifiedChannelMessageSearchArgs {
            channel_ids: vec!["channel-1".to_string()],
            sender_ids: vec!["macro|ana@example.com".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let json = build_unified_search_request(&args)?.to_json();

    let channel = &json["query"]["bool"]["should"][0]["bool"];
    let filters = channel["filter"].to_string();
    assert!(
        filters.contains("channel-1"),
        "only the caller's channels: {filters}"
    );
    assert!(filters.contains("macro|ana@example.com"), "{filters}");
    assert!(channel.get("must").is_none(), "no word to match: {channel}");
    assert_eq!(
        json["highlight"]["fields"]["content"]["no_match_size"],
        super::super::SENDERS_ALONE_CONTENT_CHARS
    );

    let mut with_a_word = args.clone();
    with_a_word.channel_message_search_args.terms = vec!["budget".to_string()];
    let json = build_unified_search_request(&with_a_word)?.to_json();
    assert!(
        json["highlight"]["fields"]["content"]
            .get("no_match_size")
            .is_none()
    );

    let mut no_sender = args;
    no_sender.channel_message_search_args.sender_ids.clear();
    assert!(
        build_unified_search_request(&no_sender).is_err(),
        "still needs a word"
    );
    Ok(())
}

#[test]
fn a_sender_left_out_with_no_word_lists_everyone_elses_messages() -> anyhow::Result<()> {
    let args = UnifiedSearchArgs {
        search_indices: vec![OpenSearchEntityType::Channels].into_iter().collect(),
        user_id: "user".to_string(),
        page_size: 20,
        match_type: "partial".to_string(),
        channel_message_search_args: UnifiedChannelMessageSearchArgs {
            channel_ids: vec!["channel-1".to_string()],
            excluded_sender_ids: vec!["macro|ana@example.com".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let json = build_unified_search_request(&args)?.to_json();

    let channel = &json["query"]["bool"]["should"][0]["bool"];
    assert!(channel.get("must").is_none(), "no word to match: {channel}");
    assert_eq!(
        channel["must_not"],
        serde_json::json!([{"terms": {"sender_id": ["macro|ana@example.com"]}}])
    );
    assert!(
        channel["filter"].to_string().contains("channel-1"),
        "only the caller's channels: {channel}"
    );
    assert_eq!(
        json["highlight"]["fields"]["content"]["no_match_size"],
        super::super::SENDERS_ALONE_CONTENT_CHARS
    );
    Ok(())
}

#[test]
fn a_sender_with_no_word_still_leaves_out_what_a_minus_word_names() -> anyhow::Result<()> {
    let args = UnifiedSearchArgs {
        search_indices: vec![OpenSearchEntityType::Channels].into_iter().collect(),
        user_id: "user".to_string(),
        page_size: 20,
        match_type: "partial".to_string(),
        excluded_terms: vec!["draft".to_string()],
        channel_message_search_args: UnifiedChannelMessageSearchArgs {
            channel_ids: vec!["channel-1".to_string()],
            sender_ids: vec!["macro|ana@example.com".to_string()],
            ..Default::default()
        },
        ..Default::default()
    };

    let json = build_unified_search_request(&args)?.to_json();

    let channel = &json["query"]["bool"]["should"][0]["bool"];
    assert!(
        channel["must_not"].to_string().contains("draft"),
        "{channel}"
    );
    Ok(())
}

#[test]
fn mail_listed_beside_a_sender_alone_keeps_no_unmatched_text() {
    let hit = |entity_type| SearchHit {
        entity_id: uuid::Uuid::nil(),
        entity_type,
        score: None,
        highlight: crate::search::model::Highlight {
            content: vec!["the start of the body".to_string()],
            ..Default::default()
        },
        goto: None,
        updated_at: None,
    };
    let mut results = vec![
        hit(SearchEntityType::Emails),
        hit(SearchEntityType::Channels),
    ];

    drop_unmatched_mail_text(&mut results);

    assert!(results[0].highlight.content.is_empty());
    assert_eq!(results[1].highlight.content, ["the start of the body"]);
}
