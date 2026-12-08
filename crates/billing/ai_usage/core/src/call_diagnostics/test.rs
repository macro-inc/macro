use super::*;

#[test]
fn provider_reasons_parse_both_providers_vocabularies_and_collapse_unknowns() {
    assert_eq!(
        "tools_changed".parse::<ProviderCacheMiss>(),
        Ok(ProviderCacheMiss::ToolsChanged)
    );
    assert_eq!(
        "previous_message_not_found".parse::<ProviderCacheMiss>(),
        Ok(ProviderCacheMiss::ComparisonNotFound)
    );
    assert_eq!(
        "comparison_response_not_found".parse::<ProviderCacheMiss>(),
        Ok(ProviderCacheMiss::ComparisonNotFound)
    );
    assert_eq!(
        ProviderCacheMiss::ComparisonNotFound.as_str(),
        "comparison_not_found"
    );
    // Unrecognized values — including allowed-character sensitive strings —
    // must collapse to the fixed "unknown" label and never persist verbatim.
    for sensitive in [
        "region_changed",
        "alice_smith",
        "5551234567",
        "secret_prompt_word",
        "Not An Identifier!",
    ] {
        let parsed = sensitive.parse::<ProviderCacheMiss>().unwrap();
        assert_eq!(parsed, ProviderCacheMiss::Unknown, "{sensitive}");
        assert_eq!(parsed.as_str(), "unknown", "{sensitive}");
        assert_eq!(parsed.to_string(), "unknown", "{sensitive}");
    }
    assert!("".parse::<ProviderCacheMiss>().is_err());
}

#[test]
fn service_tiers_merge_default_and_standard_and_collapse_unknowns() {
    assert_eq!("default".parse::<ServiceTier>(), Ok(ServiceTier::Standard));
    assert_eq!("standard".parse::<ServiceTier>(), Ok(ServiceTier::Standard));
    assert_eq!(ServiceTier::Standard.as_str(), "standard");
    assert_eq!(ServiceTier::Standard.to_string(), "standard");
    for sensitive in ["batch", "alice_smith", "5551234567", "secret_prompt_word"] {
        let parsed = sensitive.parse::<ServiceTier>().unwrap();
        assert_eq!(parsed, ServiceTier::Unknown, "{sensitive}");
        assert_eq!(parsed.as_str(), "unknown", "{sensitive}");
        assert_eq!(parsed.to_string(), "unknown", "{sensitive}");
    }
    assert!("".parse::<ServiceTier>().is_err());
}
