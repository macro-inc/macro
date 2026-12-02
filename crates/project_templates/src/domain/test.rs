use super::*;

#[test]
fn relative_dates_are_additive_and_bounded() {
    let mut configuration: ProjectTemplateConfiguration =
        serde_json::from_value(serde_json::json!({
            "propertyIds": [],
            "descriptionMarkdown": "",
            "dates": {
                "start": { "type": "relative", "days": 0 },
                "due": { "type": "relative", "days": 14 }
            }
        }))
        .expect("relative template configuration");
    assert!(configuration.validate().is_ok());
    assert!(configuration.dates.is_some());
    let mut oversized: ProjectTemplateConfiguration = serde_json::from_value(serde_json::json!({
        "propertyIds": [],
        "descriptionMarkdown": "",
        "dates": { "start": null, "due": { "type": "relative", "days": 1000000 } }
    }))
    .expect("date bounds are domain validation");
    assert!(oversized.validate().is_err());
}

#[test]
fn legacy_absolute_dates_remain_unchanged() {
    let mut configuration: ProjectTemplateConfiguration =
        serde_json::from_value(serde_json::json!({
            "propertyIds": ["00000000-0000-0000-0000-000000000001"],
            "defaults": [{
                "propertyId": "00000000-0000-0000-0000-000000000001",
                "value": { "type": "date", "value": "2026-12-08T00:00:00Z" }
            }],
            "descriptionMarkdown": ""
        }))
        .expect("legacy date configuration");
    assert!(configuration.validate().is_ok());
    assert!(configuration.dates.is_none());
    let encoded = serde_json::to_value(configuration).expect("configuration encoding");
    assert_eq!(
        encoded["defaults"][0]["value"]["value"],
        "2026-12-08T00:00:00Z"
    );
    assert!(encoded.get("dates").is_none());
}
