use super::ThreadSummaryError;

#[test]
fn a_failed_read_names_the_read_and_its_cause() {
    let cause = std::io::Error::other("pool timed out");
    let error = ThreadSummaryError::Internal(rootcause::Report::new(cause).into_dynamic());

    let text = error.to_string();
    assert!(
        text.starts_with("Failed to fetch thread summary info: "),
        "{text}"
    );
    assert!(text.contains("pool timed out"), "{text}");
}
