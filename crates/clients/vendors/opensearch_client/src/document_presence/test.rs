use super::parse_indexed_ids;

#[test]
fn reads_the_ids_of_the_parents_found() {
    let ids = parse_indexed_ids(
        r#"{"timed_out":false,"_shards":{"total":5,"successful":5,"failed":0},
            "hits":{"hits":[{"_index":"documents_v2","_id":"doc-a"},{"_index":"documents_v2","_id":"doc-b"}]}}"#,
    )
    .unwrap();
    assert_eq!(ids.len(), 2);
    assert!(ids.contains("doc-a") && ids.contains("doc-b"));
}

#[test]
fn no_hits_means_none_is_indexed() {
    let ids = parse_indexed_ids(
        r#"{"timed_out":false,"_shards":{"total":5,"successful":5,"failed":0},"hits":{"hits":[]}}"#,
    )
    .unwrap();
    assert!(ids.is_empty());
}

#[test]
fn a_partial_answer_is_an_error_not_a_smaller_set() {
    for body in [
        r#"{"timed_out":false,"_shards":{"total":5,"successful":4,"failed":1},"hits":{"hits":[]}}"#,
        r#"{"timed_out":true,"_shards":{"total":5,"successful":5,"failed":0},"hits":{"hits":[]}}"#,
    ] {
        assert!(parse_indexed_ids(body).is_err(), "{body}");
    }
}
