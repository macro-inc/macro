use super::*;
use opensearch_query_builder::ToOpenSearchJson;

#[test]
fn inner_hits_return_only_the_segment_fields_a_hit_carries() -> anyhow::Result<()> {
    let json = CallRecordQueryBuilder::new(vec!["roadmap".to_string(), "budget".to_string()])
        .match_type("partial")
        .user_id("alice")
        .build_bool_query()?
        .build()
        .to_json();

    let must = json["bool"]["must"].as_array().expect("must array");
    assert_eq!(must.len(), 2);
    for clause in must {
        assert_eq!(
            clause["has_child"]["inner_hits"]["_source"],
            serde_json::json!([
                "transcript_id",
                "speaker_id",
                "sequence_num",
                "started_at_millis",
                "ended_at_millis"
            ]),
            "inner hits must not ship segment content: {clause:?}"
        );
    }
    Ok(())
}

#[test]
fn term_clauses_share_one_segment_budget_per_call() -> anyhow::Result<()> {
    for (terms, expected_size) in [
        (vec!["one"], 10),
        (vec!["one", "two"], 5),
        (vec!["one", "two", "three"], 3),
        (
            vec!["one", "two", "three", "four", "five", "six", "seven"],
            1,
        ),
    ] {
        for mode in [
            CallRecordSearchMode::Content,
            CallRecordSearchMode::NameContent,
        ] {
            let json =
                CallRecordQueryBuilder::new(terms.iter().map(|term| term.to_string()).collect())
                    .match_type("partial")
                    .user_id("alice")
                    .mode(mode)
                    .build_bool_query()?
                    .build()
                    .to_json();
            let clauses = match mode {
                CallRecordSearchMode::NameContent => {
                    &json["bool"]["must"][0]["bool"]["should"][0]["bool"]["must"]
                }
                CallRecordSearchMode::Content | CallRecordSearchMode::Name => &json["bool"]["must"],
            };
            let clauses = clauses.as_array().expect("content clauses");

            assert_eq!(clauses.len(), terms.len());
            for clause in clauses {
                assert_eq!(
                    clause["has_child"]["inner_hits"]["size"],
                    expected_size,
                    "{} terms, {mode:?}",
                    terms.len()
                );
            }
        }
    }
    Ok(())
}

#[test]
fn only_the_first_ten_term_clauses_carry_inner_hits() -> anyhow::Result<()> {
    let terms = [
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
        "twelve",
    ];
    let json = CallRecordQueryBuilder::new(terms.map(String::from).to_vec())
        .match_type("partial")
        .user_id("alice")
        .speaker_ids(vec!["speaker".to_string()])
        .build_bool_query()?
        .build()
        .to_json();
    let must = json["bool"]["must"].as_array().expect("must array");

    assert_eq!(must.len(), 12, "every term still has to match");
    let inner_hit_sizes: Vec<Option<u64>> = must
        .iter()
        .map(|clause| clause["has_child"]["inner_hits"]["size"].as_u64())
        .collect();
    let mut expected = vec![Some(1); 10];
    expected.extend([None, None]);
    assert_eq!(inner_hit_sizes, expected);
    assert!(
        must[11]["has_child"]["query"]["bool"]["must"].is_array(),
        "a clause past the budget keeps its term and speaker query: {:?}",
        must[11]
    );
    Ok(())
}

#[test]
fn a_left_out_term_drops_calls_it_would_match_by_name_or_a_speakers_segment() -> anyhow::Result<()>
{
    let speakers = vec!["macro|ana@example.com".to_string()];
    let built = |terms: Vec<String>, excluded: Vec<String>| -> anyhow::Result<serde_json::Value> {
        let json = CallRecordQueryBuilder::new(terms)
            .match_type("partial")
            .ids(vec!["call-1".to_string()])
            .ids_only(true)
            .speaker_ids(speakers.clone())
            .mode(CallRecordSearchMode::NameContent)
            .excluded_terms(excluded)
            .build_bool_query()?
            .build()
            .to_json();
        Ok(json)
    };

    let json = built(vec!["budget".to_string()], vec!["draft".to_string()])?;
    let as_a_term = built(vec!["draft".to_string()], vec![])?;

    let matched = &as_a_term["bool"]["must"][0]["bool"]["should"];
    let segment = &matched[0]["bool"]["must"][0]["has_child"]["query"];
    let name = &matched[1];
    assert_eq!(
        json["bool"]["must_not"],
        serde_json::json!([name, {"has_child": {"type": "segment", "query": segment}}]),
        "the left-out word matches the name or a segment the speaker said, as the term would"
    );
    Ok(())
}

#[test]
fn speakers_alone_list_the_calls_they_spoke_in_bounded_like_a_word() -> anyhow::Result<()> {
    let json = CallRecordQueryBuilder::new(Vec::new())
        .match_type("partial")
        .user_id("alice")
        .ids(vec!["call-1".to_string()])
        .ids_only(true)
        .speaker_ids(vec!["macro|ana@example.com".to_string()])
        .build_bool_query()?
        .build()
        .to_json();

    let filters = json["bool"]["filter"].to_string();
    assert!(
        filters.contains("call-1"),
        "only the caller's calls: {filters}"
    );
    let must = json["bool"]["must"].as_array().expect("must array");
    assert_eq!(must.len(), 1);
    let has_child = &must[0]["has_child"];
    assert_eq!(
        has_child["query"],
        serde_json::json!({"terms": {"speaker_id": ["macro|ana@example.com"]}})
    );
    assert_eq!(has_child["inner_hits"]["size"], INNER_HITS_PER_RESULT);
    assert_eq!(
        has_child["inner_hits"]["sort"][0]["sequence_num"]["order"], "asc",
        "the first segments they spoke, in order"
    );
    assert_eq!(
        has_child["inner_hits"]["highlight"]["max_analyzer_offset"],
        super::super::HIGHLIGHT_MAX_ANALYZER_OFFSET
    );
    assert_eq!(
        has_child["inner_hits"]["highlight"]["fields"]["content"]["no_match_size"],
        super::super::SENDERS_ALONE_CONTENT_CHARS,
        "a segment matched no word, so its text comes from its start"
    );
    Ok(())
}

#[test]
fn no_word_and_no_speaker_is_still_refused() {
    let builder = CallRecordQueryBuilder::new(Vec::new())
        .ids(vec!["call-1".to_string()])
        .ids_only(true);
    let refused = builder.build_bool_query();
    assert!(matches!(
        refused,
        Err(crate::error::OpensearchClientError::NoTermsProvided)
    ));
}

#[test]
fn a_speaker_left_out_matches_calls_only_by_what_someone_else_said() -> anyhow::Result<()> {
    let ana = vec!["macro|ana@example.com".to_string()];
    let built = |terms: Vec<String>| -> anyhow::Result<serde_json::Value> {
        Ok(CallRecordQueryBuilder::new(terms)
            .match_type("partial")
            .user_id("alice")
            .ids(vec!["call-1".to_string()])
            .ids_only(true)
            .excluded_speaker_ids(ana.clone())
            .build_bool_query()?
            .build()
            .to_json())
    };
    let not_ana = serde_json::json!([{"terms": {"speaker_id": ["macro|ana@example.com"]}}]);

    let json = built(vec!["budget".to_string()])?;
    let segment = &json["bool"]["must"][0]["has_child"]["query"]["bool"];
    assert_eq!(segment["must_not"], not_ana, "{json}");
    assert_eq!(
        segment["must"].as_array().map(Vec::len),
        Some(1),
        "the word alone, no speaker required: {segment}"
    );

    let alone = built(Vec::new())?;
    let must = alone["bool"]["must"].as_array().expect("must array");
    assert_eq!(must.len(), 1);
    assert_eq!(
        must[0]["has_child"]["query"],
        serde_json::json!({"bool": {"must_not": not_ana}}),
        "with no word, every call someone else spoke in"
    );
    Ok(())
}

#[test]
fn a_speaker_required_and_one_left_out_both_hold_on_each_segment() -> anyhow::Result<()> {
    let json = CallRecordQueryBuilder::new(vec!["budget".to_string()])
        .match_type("partial")
        .user_id("alice")
        .speaker_ids(vec!["macro|me@example.com".to_string()])
        .excluded_speaker_ids(vec!["macro|ana@example.com".to_string()])
        .build_bool_query()?
        .build()
        .to_json();
    let segment = &json["bool"]["must"][0]["has_child"]["query"]["bool"];
    assert_eq!(
        segment["must"][1],
        serde_json::json!({"terms": {"speaker_id": ["macro|me@example.com"]}})
    );
    assert_eq!(
        segment["must_not"],
        serde_json::json!([{"terms": {"speaker_id": ["macro|ana@example.com"]}}])
    );
    Ok(())
}
