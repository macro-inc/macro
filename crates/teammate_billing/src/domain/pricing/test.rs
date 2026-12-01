use super::*;

fn usd(rate: i64) -> Price {
    Price {
        rate_minor_per_hour: rate,
        currency: "USD".to_string(),
    }
}

#[test]
fn time_is_priced_per_hour_by_the_minute() {
    assert_eq!(cost_minor(60, &usd(1500)), 1500);
    assert_eq!(cost_minor(1, &usd(1500)), 25);
    assert_eq!(cost_minor(7, &usd(1000)), 117);
    assert_eq!(cost_minor(0, &usd(1500)), 0);
}

#[test]
fn a_bill_adds_agent_and_computer_time_in_one_currency() {
    let prices = Prices {
        agent: usd(1500),
        computer: usd(0),
    };
    let bill = Bill::priced(90, 600, &prices).unwrap();
    assert_eq!(
        (
            bill.agent_cost_minor,
            bill.computer_cost_minor,
            bill.total_minor
        ),
        (2250, 0, 2250)
    );
    let mixed = Prices {
        agent: usd(1500),
        computer: Price {
            rate_minor_per_hour: 10,
            currency: "EUR".to_string(),
        },
    };
    assert!(Bill::priced(1, 1, &mixed).is_err());
}

#[test]
fn months_and_forecasts() {
    let november = Month::parse("2026-11").unwrap();
    assert_eq!(november.days(), 30);
    assert_eq!(
        Month::of(NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()).end,
        NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()
    );
    assert!(Month::parse("2026-13").is_err());
    // $70 in the last 7 days is $10 a day; 10 days left.
    assert_eq!(forecast_minor(20_000, 7_000, 7, 10), 30_000);
    assert_eq!(forecast_minor(500, 500, 0, 10), 500);
}

#[test]
fn a_budget_is_positive_in_a_currency() {
    assert!(Budget::new(10_000, "USD").is_ok());
    assert!(Budget::new(0, "USD").is_err());
    assert!(Budget::new(10, "usd").is_err());
}
