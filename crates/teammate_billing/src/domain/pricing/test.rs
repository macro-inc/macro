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

fn prices(agent: i64, standard: i64, large: i64, xl: i64) -> Prices {
    Prices {
        agent: usd(agent),
        computer: ComputerPrices {
            standard: usd(standard),
            large: usd(large),
            xl: usd(xl),
        },
    }
}

#[test]
fn a_bill_adds_agent_time_and_each_sizes_computer_time_in_one_currency() {
    let prices = prices(1133, 21, 42, 84);
    // 90 agent minutes; a Standard computer awake 10 hours, then a Large
    // one 2 hours (the teammate moved up a size mid-month).
    let bill = Bill::priced(
        90,
        &[
            (ComputerSize::Standard, 400),
            (ComputerSize::Large, 120),
            (ComputerSize::Standard, 200),
        ],
        &prices,
    )
    .unwrap();
    assert_eq!(bill.agent_cost_minor, 1700, "$11.33 × 1.5 h, rounded");
    assert_eq!(
        bill.computers,
        vec![
            ComputerLine {
                size: ComputerSize::Standard,
                minutes: 600,
                rate_minor_per_hour: 21,
                cost_minor: 210,
            },
            ComputerLine {
                size: ComputerSize::Large,
                minutes: 120,
                rate_minor_per_hour: 42,
                cost_minor: 84,
            },
        ]
    );
    assert_eq!(
        (
            bill.computer_minutes,
            bill.computer_cost_minor,
            bill.total_minor
        ),
        (720, 294, 1994)
    );
    let mut mixed = prices.clone();
    mixed.computer.xl.currency = "EUR".to_string();
    assert!(Bill::priced(1, &[], &mixed).is_err());
    assert!(mixed.hourly().is_err());
}

#[test]
fn a_working_hour_is_the_agent_plus_the_computer() {
    let hourly = prices(1133, 21, 42, 84).hourly().unwrap();
    assert_eq!(hourly.currency, "USD");
    assert_eq!(
        hourly
            .sizes
            .iter()
            .map(|rate| (
                rate.size,
                rate.agent_minor,
                rate.computer_minor,
                rate.total_minor
            ))
            .collect::<Vec<_>>(),
        vec![
            (ComputerSize::Standard, 1133, 21, 1154),
            (ComputerSize::Large, 1133, 42, 1175),
            (ComputerSize::Xl, 1133, 84, 1217),
        ]
    );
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
