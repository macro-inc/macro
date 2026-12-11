use std::net::IpAddr;

use super::{CallerNetwork, SignInBudgetScope, code_request_budgets};

fn network(address: &str) -> CallerNetwork {
    CallerNetwork::of(Some(address.parse::<IpAddr>().expect("test address")))
}

#[test]
fn an_ipv4_caller_is_its_own_network() {
    assert_eq!(network("203.0.113.7").to_string(), "203.0.113.7");
    assert_ne!(network("203.0.113.7"), network("203.0.113.8"));
}

/// One subscriber picks freely among the addresses of its /64, so a caller
/// changing them stays one network.
#[test]
fn an_ipv6_caller_is_counted_by_its_64() {
    assert_eq!(
        network("2001:db8:1:2:aaaa::1"),
        network("2001:db8:1:2:ffff:ffff:ffff:ffff"),
    );
    assert_eq!(network("2001:db8:1:2::9").to_string(), "2001:db8:1:2::/64");
    assert_ne!(network("2001:db8:1:2::1"), network("2001:db8:1:3::1"));
}

#[test]
fn an_ipv4_mapped_ipv6_caller_is_the_ipv4_address() {
    assert_eq!(network("::ffff:203.0.113.7"), network("203.0.113.7"));
}

#[test]
fn callers_without_an_address_share_one_network() {
    assert_eq!(CallerNetwork::of(None), CallerNetwork::Unknown);
}

#[test]
fn a_code_request_spends_from_its_network_and_its_sign_in() {
    let caller = network("203.0.113.7");

    let budgets = code_request_budgets(caller, "session-1");

    let scopes: Vec<_> = budgets.iter().map(|budget| &budget.scope).collect();
    assert_eq!(
        scopes,
        [
            &SignInBudgetScope::Network(caller),
            &SignInBudgetScope::Network(caller),
            &SignInBudgetScope::Session("session-1".to_owned()),
        ],
    );
    assert!(
        budgets[0].limit.window < budgets[1].limit.window,
        "a burst window and a daily one"
    );
}
