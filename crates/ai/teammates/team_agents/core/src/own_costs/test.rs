use chrono::NaiveDate;

use super::*;

fn day(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

#[test]
fn spend_is_summed_over_today_the_last_7_and_the_last_30_utc_days() {
    let costs = TeamAgentOwnCosts::ending(
        day("2026-12-04"),
        &[
            DailyModelCost {
                day: day("2026-11-04"),
                cost_cents: 999,
                counted_cost_cents: 999,
            },
            DailyModelCost {
                day: day("2026-11-05"),
                cost_cents: 400,
                counted_cost_cents: 400,
            },
            DailyModelCost {
                day: day("2026-11-28"),
                cost_cents: 300,
                counted_cost_cents: 0,
            },
            DailyModelCost {
                day: day("2026-12-01"),
                cost_cents: 250,
                counted_cost_cents: 0,
            },
            DailyModelCost {
                day: day("2026-12-04"),
                cost_cents: 100,
                counted_cost_cents: 100,
            },
        ],
    );

    assert_eq!(costs.currency, CostCurrency::Usd);
    assert_eq!(
        costs.today,
        TeamAgentSpend {
            since: day("2026-12-04"),
            model_cost_cents: 100,
            counted_cost_cents: 100,
        }
    );
    assert_eq!(
        costs.last7_days,
        TeamAgentSpend {
            since: day("2026-11-28"),
            model_cost_cents: 650,
            counted_cost_cents: 100,
        }
    );
    assert_eq!(
        costs.last30_days,
        TeamAgentSpend {
            since: day("2026-11-05"),
            model_cost_cents: 1050,
            counted_cost_cents: 500,
        }
    );
    assert_eq!(costs.days.len(), 30);
    assert_eq!(
        costs.days.first(),
        Some(&TeamAgentCostDay {
            date: day("2026-11-05"),
            model_cost_cents: 400,
        })
    );
    assert_eq!(
        costs.days.last(),
        Some(&TeamAgentCostDay {
            date: day("2026-12-04"),
            model_cost_cents: 100,
        })
    );
}

#[test]
fn the_wire_names_each_period() {
    let json = serde_json::to_value(TeamAgentOwnCosts::ending(day("2026-12-04"), &[])).unwrap();
    assert_eq!(json["currency"], "usd");
    assert_eq!(json["today"]["since"], "2026-12-04");
    assert_eq!(json["last7Days"]["since"], "2026-11-28");
    assert_eq!(json["last30Days"]["modelCostCents"], 0);
    assert_eq!(json["last30Days"]["countedCostCents"], 0);
    assert_eq!(json["days"][0]["date"], "2026-11-05");
}
