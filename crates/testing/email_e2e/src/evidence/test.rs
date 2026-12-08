use serde_json::json;

use super::{Asked, QueueStep, Recorder, Served, counted, path_shape, shape, without_literals};

#[test]
fn a_shape_keeps_tags_and_drops_content() {
    let message = json!({
        "operation": { "upsert_message": { "provider_message_id": "18c2f0a9", "attempt": 3 } },
        "link_id": "0190d4b2-7a51-7c3e-9f5e-2f1d6f1f3a10",
        "to": ["ada@example.com", "grace@example.com"],
        "urgent": true,
        "note": null,
        "field": "starred",
        "terms": "invoice",
        "labels": ["Receipts"],
    });
    assert_eq!(
        shape(&message),
        json!({
            "operation": { "upsert_message": { "provider_message_id": "<str>", "attempt": 0 } },
            "link_id": "<str>",
            "to": ["<str>"],
            "urgent": true,
            "note": null,
            "field": "starred",
            "terms": "<str>",
            "labels": ["<str>"],
        })
    );
}

#[test]
fn a_path_shape_drops_ids() {
    assert_eq!(
        path_shape("/message/user/macro|ada@example.com?x=1"),
        "/message/user/{}"
    );
    assert_eq!(path_shape("/internal/health"), "/internal/health");
}

#[test]
fn equal_items_are_counted_once() {
    let items = counted([json!({"a": 1}), json!({"a": 2}), json!({"a": 1})]);
    assert_eq!(
        items,
        vec![json!({"a": 1, "count": 2}), json!({"a": 2, "count": 1})]
    );
}

#[test]
fn a_message_is_handled_once_it_is_deleted() {
    let recorder = Recorder::default();
    let queue = "http://sqs/000000000000/e2e-1-gmail-ops";
    let body = json!({ "operation": "archive" }).to_string();
    let receive = json!({ "QueueUrl": queue }).to_string();
    let received = json!({
        "Messages": [
            { "Body": body, "ReceiptHandle": "first" },
            { "Body": body, "ReceiptHandle": "second" },
        ]
    })
    .to_string();
    recorder.queue_call("ReceiveMessage", receive.as_bytes(), received.as_bytes());
    assert_eq!(recorder.handled_queue_messages(queue), 0);
    let delete = json!({ "QueueUrl": queue, "ReceiptHandle": "first" }).to_string();
    recorder.queue_call("DeleteMessage", delete.as_bytes(), b"{}");
    // A second delete of the same receipt is not a second message.
    recorder.queue_call("DeleteMessage", delete.as_bytes(), b"{}");

    assert_eq!(recorder.handled_queue_messages(queue), 1);
    let seen = recorder.seen();
    let shape = json!({ "operation": "archive" }).to_string();
    assert_eq!(
        seen.queue
            .get(&(queue.to_owned(), QueueStep::Received, shape.clone())),
        Some(&2)
    );
    assert_eq!(
        seen.queue
            .get(&(queue.to_owned(), QueueStep::Handled, shape)),
        Some(&1)
    );
}

/// A batch answers 200 when only some of its entries went through: the
/// ones it says failed were neither sent nor handled.
#[test]
fn a_failed_entry_of_a_batch_is_not_counted() {
    let recorder = Recorder::default();
    let queue = "http://sqs/000000000000/e2e-1-gmail-ops";
    let body = json!({ "operation": "archive" }).to_string();
    let entries = |key: &str| {
        json!({
            "QueueUrl": queue,
            "Entries": [{ "Id": "0", key: body }, { "Id": "1", key: body }],
        })
        .to_string()
    };
    let one_failed =
        json!({ "Successful": [{ "Id": "0" }], "Failed": [{ "Id": "1" }] }).to_string();
    recorder.queue_call(
        "SendMessageBatch",
        entries("MessageBody").as_bytes(),
        one_failed.as_bytes(),
    );
    let receive = json!({ "QueueUrl": queue }).to_string();
    let received = json!({
        "Messages": [
            { "Body": body, "ReceiptHandle": body },
        ]
    })
    .to_string();
    recorder.queue_call("ReceiveMessage", receive.as_bytes(), received.as_bytes());
    let failed = json!({ "Successful": [], "Failed": [{ "Id": "0" }, { "Id": "1" }] }).to_string();
    recorder.queue_call(
        "DeleteMessageBatch",
        entries("ReceiptHandle").as_bytes(),
        failed.as_bytes(),
    );

    let seen = recorder.seen();
    let shape = json!({ "operation": "archive" }).to_string();
    let count = |step| {
        seen.queue
            .get(&(queue.to_owned(), step, shape.clone()))
            .copied()
    };
    assert_eq!(count(QueueStep::Sent), Some(1));
    assert_eq!(count(QueueStep::Handled), None);
}

#[test]
fn a_graphql_request_is_kept_by_its_query() {
    let recorder = Recorder::default();
    let body =
        json!({ "query": "{ emailThreads { id } }", "variables": { "to": "ada@example.com" } })
            .to_string();
    for answer in [
        json!({ "data": { "emailThreads": [] } }),
        json!({ "data": null, "errors": [{ "message": "no" }] }),
    ] {
        recorder.served(&Served {
            service: "document_storage_service",
            method: "POST",
            path: "/graphql",
            query: None,
            body: body.as_bytes(),
            status: 200,
            answer: answer.to_string().as_bytes(),
        });
    }

    let seen = recorder.seen();
    let key = |answered| Asked {
        service: "document_storage_service".to_owned(),
        query: "{ emailThreads { id } }".to_owned(),
        variables: json!({ "to": "<str>" }).to_string(),
        answered,
    };
    assert_eq!(seen.graphql.get(&key(true)), Some(&1));
    assert_eq!(seen.graphql.get(&key(false)), Some(&1));
}

#[test]
fn a_request_is_kept_with_the_shape_of_its_query_and_body() {
    let recorder = Recorder::default();
    let body =
        json!({ "value": [{ "lifecycleEvent": "missed", "subscriptionId": "4f1c" }] }).to_string();
    recorder.served(&Served {
        service: "email_service",
        method: "POST",
        path: "/outlook/webhook/4f1c22",
        query: Some("validationToken=abc%20def&query=invoice&sort_method=viewed&force_share=true"),
        body: body.as_bytes(),
        status: 202,
        answer: b"",
    });

    let seen = recorder.seen();
    let request = seen.http.keys().next().unwrap();
    assert_eq!(request.path, "/outlook/webhook/{}");
    assert_eq!(
        request.query,
        "force_share=true&query&sort_method=viewed&validationToken"
    );
    assert_eq!(
        request.body,
        json!({ "value": [{ "lifecycleEvent": "missed", "subscriptionId": "<str>" }] }).to_string()
    );
    assert_eq!(seen.http.values().copied().collect::<Vec<_>>(), vec![1]);
}

#[test]
fn a_graphql_document_loses_what_was_written_into_it() {
    assert_eq!(
        without_literals(r#"query { search(text: "the \"plan\" for May") { id } tag(name: "x") }"#),
        r#"query { search(text: "") { id } tag(name: "") }"#
    );
}

#[test]
fn a_graphql_document_loses_its_block_strings_and_comments() {
    assert_eq!(
        without_literals(
            "query {\n  # find \"May\" plans\n  search(text: \"\"\"say \"hello world\" now\"\"\") { id }\n  tag(name: \"x\")\n}"
        ),
        "query {\n  \n  search(text: \"\"\"\"\"\") { id }\n  tag(name: \"\")\n}"
    );
}
