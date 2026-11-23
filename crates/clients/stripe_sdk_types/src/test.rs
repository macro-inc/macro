//! The parse and serde contract cores rely on, read through the generic
//! names so a different binding cannot silently loosen it.

use std::any::TypeId;

use stripe_provider::StripeTypes;

use super::StripeSdk;

type Customer = <StripeSdk as StripeTypes>::CustomerId;
type Event = <StripeSdk as StripeTypes>::EventId;
type Invoice = <StripeSdk as StripeTypes>::InvoiceId;
type Price = <StripeSdk as StripeTypes>::PriceId;
type Product = <StripeSdk as StripeTypes>::ProductId;
type Subscription = <StripeSdk as StripeTypes>::SubscriptionId;
type SubscriptionItem = <StripeSdk as StripeTypes>::SubscriptionItemId;
type Schedule = <StripeSdk as StripeTypes>::SubscriptionScheduleId;
type Checkout = <StripeSdk as StripeTypes>::CheckoutSessionId;
type CreditNote = <StripeSdk as StripeTypes>::CreditNoteId;
type Refund = <StripeSdk as StripeTypes>::RefundId;
type Status = <StripeSdk as StripeTypes>::SubscriptionStatus;

fn same<Bound: 'static, Sdk: 'static>() -> bool {
    TypeId::of::<Bound>() == TypeId::of::<Sdk>()
}

#[test]
fn binding_names_the_sdk_types() {
    assert!(same::<Checkout, stripe::CheckoutSessionId>());
    assert!(same::<CreditNote, stripe::CreditNoteId>());
    assert!(same::<Customer, stripe::CustomerId>());
    assert!(same::<Event, stripe::EventId>());
    assert!(same::<Invoice, stripe::InvoiceId>());
    assert!(same::<Price, stripe::PriceId>());
    assert!(same::<Product, stripe::ProductId>());
    assert!(same::<Refund, stripe::RefundId>());
    assert!(same::<Subscription, stripe::SubscriptionId>());
    assert!(same::<SubscriptionItem, stripe::SubscriptionItemId>());
    assert!(same::<Schedule, stripe::SubscriptionScheduleId>());
    assert!(same::<Status, stripe::SubscriptionStatus>());
}

#[test]
fn credit_note_and_refund_ids_keep_their_prefixes() {
    assert!("cn_1".parse::<CreditNote>().is_ok());
    assert!("re_1".parse::<CreditNote>().is_err());
    // A refund id has two prefixes.
    for accepted in ["re_1", "pyr_1", "re_"] {
        assert!(accepted.parse::<Refund>().is_ok(), "{accepted}");
    }
    for rejected in ["", "cn_1", "py_1", "RE_1"] {
        assert!(rejected.parse::<Refund>().is_err(), "{rejected}");
    }
    assert_eq!(
        "cn_1".parse::<Refund>().unwrap_err().to_string(),
        r#"invalid `RefundId`, expected id to start with "re_" or "pyr_""#
    );
}

#[test]
fn prefixed_ids_accept_the_prefix_with_any_suffix_and_nothing_else() {
    for accepted in ["cus_", "cus_123", "cus_ x"] {
        assert!(accepted.parse::<Customer>().is_ok(), "{accepted}");
    }
    for rejected in ["", "CUS_1", " cus_1", "cu_1"] {
        assert!(rejected.parse::<Customer>().is_err(), "{rejected}");
    }
    assert!("evt_1".parse::<Event>().is_ok());
    assert!("in_1".parse::<Invoice>().is_ok());
    assert!("".parse::<Invoice>().is_err());
    assert!("si_1".parse::<SubscriptionItem>().is_ok());
    assert!("cs_1".parse::<Checkout>().is_ok());
    assert!("sub_sched_1".parse::<Schedule>().is_ok());
    assert!("sub_1".parse::<Schedule>().is_err());
    // A schedule id starts with `sub_`, so it parses as a subscription id.
    assert!("sub_sched_1".parse::<Subscription>().is_ok());
    assert!("si_1".parse::<Subscription>().is_err());
}

#[test]
fn prefix_errors_keep_the_sdk_message() {
    let error = "sub_1".parse::<Customer>().unwrap_err();
    assert_eq!(
        error.to_string(),
        r#"invalid `CustomerId`, expected id to start with "cus_""#
    );
    let error = serde_json::from_str::<Customer>(r#""sub_1""#).unwrap_err();
    assert!(
        error.to_string().starts_with("invalid `CustomerId`"),
        "{error}"
    );
}

#[test]
fn price_and_product_ids_accept_any_string() {
    for any in ["", " ", "custom", "prod_1", "price_1"] {
        assert_eq!(any.parse::<Price>().unwrap().as_ref(), any);
        assert_eq!(any.parse::<Product>().unwrap().as_ref(), any);
    }
}

#[test]
fn invoice_null_and_empty_deserialize_to_the_empty_sentinel_that_serializes_as_null() {
    for sentinel in ["null", r#""""#] {
        let invoice: Invoice = serde_json::from_str(sentinel).unwrap();
        assert!(invoice.is_none(), "{sentinel}");
        assert_eq!(serde_json::to_string(&invoice).unwrap(), "null");
    }
    let invoice: Invoice = serde_json::from_str(r#""in_1""#).unwrap();
    assert_eq!(serde_json::to_string(&invoice).unwrap(), r#""in_1""#);
    assert!(serde_json::from_str::<Invoice>(r#""ch_1""#).is_err());
}

#[test]
fn status_reads_exactly_the_eight_wire_spellings() {
    for spelling in [
        "active",
        "canceled",
        "incomplete",
        "incomplete_expired",
        "past_due",
        "paused",
        "trialing",
        "unpaid",
    ] {
        let status: Status = serde_json::from_str(&format!("\"{spelling}\"")).unwrap();
        assert_eq!(status.as_ref(), spelling);
        assert_eq!(status.to_string(), spelling);
    }
    for unknown in [r#""ended""#, r#""Active""#, "null", "1"] {
        assert!(
            serde_json::from_str::<Status>(unknown).is_err(),
            "{unknown}"
        );
    }
}

#[test]
fn status_constants_are_the_sdk_variants() {
    assert_eq!(StripeSdk::ACTIVE, stripe::SubscriptionStatus::Active);
    assert_eq!(
        StripeSdk::INCOMPLETE,
        stripe::SubscriptionStatus::Incomplete
    );
    assert_eq!(StripeSdk::TRIALING, stripe::SubscriptionStatus::Trialing);
}
