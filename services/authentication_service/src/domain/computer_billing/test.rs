use super::*;
use std::str::FromStr;

#[test]
fn an_unset_price_is_not_sold() {
    let prices = ComputerPrices {
        monthly: Some(stripe::PriceId::from_str("price_computer_month").unwrap()),
        yearly: None,
    };
    assert_eq!(prices.price_id(BillingInterval::Year), None);
    assert_eq!(
        prices
            .price_id(BillingInterval::Month)
            .map(stripe::PriceId::as_str),
        Some("price_computer_month")
    );
    assert!(!prices.is_empty());
    assert!(
        ComputerPrices {
            monthly: None,
            yearly: None
        }
        .is_empty()
    );
}
