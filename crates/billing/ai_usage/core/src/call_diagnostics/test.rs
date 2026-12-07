use super::*;

#[test]
fn provider_reasons_parse_both_providers_vocabularies_and_keep_new_ones() {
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
        "region_changed".parse::<ProviderCacheMiss>(),
        Ok(ProviderCacheMiss::Unknown("region_changed".to_owned()))
    );
    assert_eq!(
        ProviderCacheMiss::ComparisonNotFound.to_string(),
        "comparison_not_found"
    );
    assert_eq!(
        ProviderCacheMiss::Unknown("region_changed".to_owned()).to_string(),
        "region_changed"
    );
}

#[test]
fn service_tiers_merge_default_and_standard() {
    assert_eq!("default".parse::<ServiceTier>(), Ok(ServiceTier::Standard));
    assert_eq!("standard".parse::<ServiceTier>(), Ok(ServiceTier::Standard));
    assert_eq!(ServiceTier::Standard.to_string(), "standard");
    assert_eq!(
        ServiceTier::Unknown("batch".to_owned()).to_string(),
        "batch"
    );
}
