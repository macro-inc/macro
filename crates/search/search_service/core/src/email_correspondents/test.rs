use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use opensearch_types::search::emails::{
    EmailCorrespondentAggregationArgs, EmailCorrespondentAggregationResult,
    EmailCorrespondentBucket, EmailCorrespondentRole,
};
use rootcause::Report;
use uuid::Uuid;

use crate::access::SearchInbox;

use super::{
    CorrespondentContactName, CorrespondentOperator, CorrespondentQuery, CorrespondentSuggestion,
    EmailCorrespondentSource, EmailCorrespondentsService,
};

#[derive(Default, Clone)]
struct FakeCorrespondentSource {
    inboxes_by_user: HashMap<String, Vec<SearchInbox>>,
    buckets_by_link: HashMap<Uuid, Vec<EmailCorrespondentBucket>>,
    names_by_link: HashMap<Uuid, Vec<(String, String)>>,
    recorded_args: Arc<Mutex<Vec<EmailCorrespondentAggregationArgs>>>,
}

impl EmailCorrespondentSource for FakeCorrespondentSource {
    async fn search_inboxes(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Vec<SearchInbox>, Report> {
        Ok(self
            .inboxes_by_user
            .get(user.as_ref())
            .cloned()
            .unwrap_or_default())
    }

    async fn correspondent_buckets(
        &self,
        args: EmailCorrespondentAggregationArgs,
    ) -> Result<EmailCorrespondentAggregationResult, Report> {
        self.recorded_args
            .lock()
            .expect("args lock")
            .push(args.clone());

        let mut merged: HashMap<String, (u64, Option<i64>)> = HashMap::new();
        for link_str in &args.link_ids {
            let Ok(link_id) = Uuid::parse_str(link_str) else {
                continue;
            };
            if let Some(buckets) = self.buckets_by_link.get(&link_id) {
                for bucket in buckets {
                    let entry = merged.entry(bucket.email.clone()).or_insert((0, None));
                    entry.0 += bucket.doc_count;
                    entry.1 = match (entry.1, bucket.latest_sent_at_millis) {
                        (Some(a), Some(b)) => Some(a.max(b)),
                        (Some(a), None) => Some(a),
                        (None, b) => b,
                    };
                }
            }
        }
        Ok(EmailCorrespondentAggregationResult {
            buckets: merged
                .into_iter()
                .map(
                    |(email, (doc_count, latest_sent_at_millis))| EmailCorrespondentBucket {
                        email,
                        doc_count,
                        latest_sent_at_millis,
                    },
                )
                .collect(),
            timed_out: false,
        })
    }

    async fn contact_names(
        &self,
        link_ids: &[Uuid],
        emails: &[String],
    ) -> Result<Vec<CorrespondentContactName>, Report> {
        let wanted: std::collections::HashSet<String> =
            emails.iter().map(|e| e.to_lowercase()).collect();
        let mut out = Vec::new();
        for link_id in link_ids {
            if let Some(entries) = self.names_by_link.get(link_id) {
                for (email, name) in entries {
                    if wanted.contains(&email.to_lowercase()) {
                        out.push(CorrespondentContactName {
                            link_id: *link_id,
                            email: email.to_lowercase(),
                            name: name.clone(),
                        });
                    }
                }
            }
        }
        Ok(out)
    }
}

fn user_id(raw: &'static str) -> MacroUserId<Lowercase<'static>> {
    MacroUserId::parse_from_str(raw)
        .expect("valid macro user id")
        .lowercase()
}

#[tokio::test]
async fn scopes_to_readable_non_deleting_links_including_delegated_and_excludes_strangers() {
    let own_link = Uuid::from_u128(1);
    let delegated_link = Uuid::from_u128(2);
    let deleting_link = Uuid::from_u128(3);
    let stranger_link = Uuid::from_u128(99);

    let mut source = FakeCorrespondentSource::default();
    source.inboxes_by_user.insert(
        "macro|alice@example.com".to_string(),
        vec![
            SearchInbox {
                link_id: own_link,
                deleting: false,
            },
            SearchInbox {
                link_id: delegated_link,
                deleting: false,
            },
            SearchInbox {
                link_id: deleting_link,
                deleting: true,
            },
        ],
    );
    source.inboxes_by_user.insert(
        "macro|bob@example.com".to_string(),
        vec![SearchInbox {
            link_id: stranger_link,
            deleting: false,
        }],
    );

    source.buckets_by_link.insert(
        own_link,
        vec![EmailCorrespondentBucket {
            email: "receipts@ billing.example.com".replace(' ', ""),
            doc_count: 4,
            latest_sent_at_millis: Some(2_000),
        }],
    );
    source.buckets_by_link.insert(
        delegated_link,
        vec![EmailCorrespondentBucket {
            email: "updates@billing.example.com".to_string(),
            doc_count: 2,
            latest_sent_at_millis: Some(3_000),
        }],
    );
    source.buckets_by_link.insert(
        deleting_link,
        vec![EmailCorrespondentBucket {
            email: "deleting-only@billing.example.com".to_string(),
            doc_count: 9,
            latest_sent_at_millis: Some(9_000),
        }],
    );
    source.buckets_by_link.insert(
        stranger_link,
        vec![EmailCorrespondentBucket {
            email: "secret@billing.example.com".to_string(),
            doc_count: 50,
            latest_sent_at_millis: Some(10_000),
        }],
    );
    source.names_by_link.insert(
        own_link,
        vec![(
            "receipts@billing.example.com".to_string(),
            "Billing Receipts".to_string(),
        )],
    );
    source.names_by_link.insert(
        stranger_link,
        vec![(
            "updates@billing.example.com".to_string(),
            "Stranger Private Label".to_string(),
        )],
    );

    let recorded = source.recorded_args.clone();
    let service = EmailCorrespondentsService(source);
    let alice = user_id("macro|alice@example.com");

    let suggestions = service
        .suggest(
            &alice,
            CorrespondentQuery {
                operator: CorrespondentOperator::From,
                query: "billing".to_string(),
                limit: None,
            },
        )
        .await
        .expect("suggestions");

    assert_eq!(
        suggestions,
        vec![
            CorrespondentSuggestion {
                email: "receipts@billing.example.com".to_string(),
                name: Some("Billing Receipts".to_string()),
            },
            CorrespondentSuggestion {
                email: "updates@billing.example.com".to_string(),
                name: None,
            },
        ]
    );

    let calls = recorded.lock().expect("args lock");
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0].link_ids,
        vec![own_link.to_string(), delegated_link.to_string()]
    );
    assert_eq!(calls[0].role, EmailCorrespondentRole::From);
}

#[tokio::test]
async fn suggests_automated_and_display_name_senders_and_filters_to_corecipients() {
    let link = Uuid::from_u128(10);
    let mut source = FakeCorrespondentSource::default();
    source.inboxes_by_user.insert(
        "macro|viewer@example.com".to_string(),
        vec![SearchInbox {
            link_id: link,
            deleting: false,
        }],
    );
    source.buckets_by_link.insert(
        link,
        vec![
            EmailCorrespondentBucket {
                email: "receipts@payments.example.com".to_string(),
                doc_count: 12,
                latest_sent_at_millis: Some(5_000),
            },
            EmailCorrespondentBucket {
                email: "support@payments.example.com".to_string(),
                doc_count: 3,
                latest_sent_at_millis: Some(6_000),
            },
            EmailCorrespondentBucket {
                email: "no-reply@alerts.example.com".to_string(),
                doc_count: 8,
                latest_sent_at_millis: Some(4_000),
            },
            EmailCorrespondentBucket {
                email: "unrelated-corecipient@other.example.com".to_string(),
                doc_count: 20,
                latest_sent_at_millis: Some(9_000),
            },
            EmailCorrespondentBucket {
                email: "agent-1@agents.macro.invalid".to_string(),
                doc_count: 10,
                latest_sent_at_millis: Some(9_500),
            },
        ],
    );
    source.names_by_link.insert(
        link,
        vec![
            (
                "receipts@payments.example.com".to_string(),
                "Payments Team".to_string(),
            ),
            (
                "support@payments.example.com".to_string(),
                "support@payments.example.com".to_string(),
            ),
        ],
    );

    let service = EmailCorrespondentsService(source);
    let viewer = user_id("macro|viewer@example.com");

    // Display-name and domain match on `to:payments` drops unrelated co-recipients and `.invalid`.
    let payments = service
        .suggest(
            &viewer,
            CorrespondentQuery {
                operator: CorrespondentOperator::To,
                query: "Payments".to_string(),
                limit: Some(10),
            },
        )
        .await
        .expect("payments suggestions");
    assert_eq!(
        payments,
        vec![
            CorrespondentSuggestion {
                email: "receipts@payments.example.com".to_string(),
                name: Some("Payments Team".to_string()),
            },
            CorrespondentSuggestion {
                email: "support@payments.example.com".to_string(),
                name: None,
            },
        ]
    );

    // `from:noreply` also keeps hyphenated `no-reply@...` senders.
    let noreply = service
        .suggest(
            &viewer,
            CorrespondentQuery {
                operator: CorrespondentOperator::From,
                query: "noreply".to_string(),
                limit: Some(5),
            },
        )
        .await
        .expect("noreply suggestions");
    assert_eq!(
        noreply,
        vec![CorrespondentSuggestion {
            email: "no-reply@alerts.example.com".to_string(),
            name: None,
        }]
    );
}

#[tokio::test]
async fn short_queries_below_three_characters_do_not_query_opensearch() {
    let link = Uuid::from_u128(42);
    let mut source = FakeCorrespondentSource::default();
    source.inboxes_by_user.insert(
        "macro|viewer@example.com".to_string(),
        vec![SearchInbox {
            link_id: link,
            deleting: false,
        }],
    );
    source.buckets_by_link.insert(
        link,
        vec![EmailCorrespondentBucket {
            email: "hr@company.example.com".to_string(),
            doc_count: 5,
            latest_sent_at_millis: Some(1_000),
        }],
    );

    let recorded = source.recorded_args.clone();
    let service = EmailCorrespondentsService(source);
    let viewer = user_id("macro|viewer@example.com");

    for short in ["", "h", "hr", "@c", "@co", "a@", "a b", "a b c"] {
        let out = service
            .suggest(
                &viewer,
                CorrespondentQuery {
                    operator: CorrespondentOperator::From,
                    query: short.to_string(),
                    limit: None,
                },
            )
            .await
            .expect("empty short query");
        assert!(out.is_empty(), "expected {short:?} to return empty");
    }
    assert!(recorded.lock().expect("args lock").is_empty());

    let anchored = service
        .suggest(
            &viewer,
            CorrespondentQuery {
                operator: CorrespondentOperator::From,
                query: "hr@".to_string(),
                limit: None,
            },
        )
        .await
        .expect("anchored hr@");
    assert_eq!(
        anchored,
        vec![CorrespondentSuggestion {
            email: "hr@company.example.com".to_string(),
            name: None,
        }]
    );
    assert_eq!(recorded.lock().expect("args lock").len(), 1);
}
