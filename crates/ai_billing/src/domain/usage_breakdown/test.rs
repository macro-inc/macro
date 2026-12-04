use super::*;
use chrono::TimeZone;

fn december() -> BillingPeriod {
    BillingPeriod {
        start: Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap(),
        end: Utc.with_ymd_and_hms(2027, 1, 1, 0, 0, 0).unwrap(),
    }
}

#[test]
fn categories_share_the_usage_and_scale_to_the_bar() {
    // $3 of routines and $1 of documents; the bar shows 40% of the limit.
    let breakdown = usage_breakdown(
        BreakdownPeriod::Current,
        december(),
        vec![
            CategoryCost {
                category: UsageCategory::Documents,
                usd: 1.0,
                top: vec![],
            },
            CategoryCost {
                category: UsageCategory::Routines,
                usd: 3.0,
                top: vec![
                    SourceCost {
                        source: UsageSource::Routine {
                            id: Uuid::from_u128(1),
                        },
                        usd: 0.5,
                    },
                    SourceCost {
                        source: UsageSource::Routine {
                            id: Uuid::from_u128(2),
                        },
                        usd: 2.0,
                    },
                ],
            },
        ],
        400,
        Some(1000),
    );

    assert_eq!(breakdown.percent_of_limit_used, Some(40.0));
    assert_eq!(
        breakdown.categories,
        vec![
            CategoryShare {
                category: UsageCategory::Routines,
                percent_of_usage: 75.0,
                percent_of_limit: Some(30.0),
                top: vec![
                    SourceShare {
                        source: UsageSource::Routine {
                            id: Uuid::from_u128(2)
                        },
                        percent_of_usage: 50.0,
                        percent_of_limit: Some(20.0),
                    },
                    SourceShare {
                        source: UsageSource::Routine {
                            id: Uuid::from_u128(1)
                        },
                        percent_of_usage: 12.5,
                        percent_of_limit: Some(5.0),
                    },
                ],
            },
            CategoryShare {
                category: UsageCategory::Documents,
                percent_of_usage: 25.0,
                percent_of_limit: Some(10.0),
                top: vec![],
            },
        ]
    );
}

#[test]
fn a_plan_without_a_limit_has_no_share_of_it() {
    let breakdown = usage_breakdown(
        BreakdownPeriod::Previous,
        december(),
        vec![CategoryCost {
            category: UsageCategory::SdkAndApi,
            usd: 2.0,
            top: vec![],
        }],
        0,
        None,
    );

    assert_eq!(breakdown.percent_of_limit_used, None);
    assert_eq!(breakdown.categories[0].percent_of_usage, 100.0);
    assert_eq!(breakdown.categories[0].percent_of_limit, None);
}

#[test]
fn no_usage_has_no_categories() {
    let breakdown = usage_breakdown(
        BreakdownPeriod::Current,
        december(),
        vec![CategoryCost {
            category: UsageCategory::Other,
            usd: 0.0,
            top: vec![],
        }],
        0,
        Some(1000),
    );

    assert_eq!(breakdown.percent_of_limit_used, Some(0.0));
    assert!(breakdown.categories.is_empty());
}
