use super::*;

fn delivered() -> Result<Delivery> {
    Ok(Delivery {
        user_id: "macro|user@example.com".to_owned(),
        active: true,
    })
}

#[test]
fn a_send_with_no_failed_publish_reports_nothing() {
    assert!(publish_failures(&[delivered(), delivered()]).is_none());
}

#[test]
fn failed_publishes_are_counted_once_per_send_with_the_first_error() {
    let results = vec![
        delivered(),
        Err(anyhow::anyhow!("first timeout")),
        Err(anyhow::anyhow!("second timeout")),
        delivered(),
        Err(anyhow::anyhow!("third timeout")),
    ];

    let failures = publish_failures(&results).unwrap();

    assert_eq!(failures.failed, 3);
    assert_eq!(failures.first.to_string(), "first timeout");
}
