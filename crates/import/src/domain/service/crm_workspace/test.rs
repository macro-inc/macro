use super::*;

/// A CRM source with no provider-specific link rule.
const OTHER: CrmKinds = CrmKinds {
    source: ImportSource::Notion,
    ..CrmKinds::HUBSPOT
};

const HUBSPOT_DEAL: &str = "https://app.hubspot.com/contacts/7/record/0-3/31";

#[test]
fn a_hubspot_record_is_the_same_deal_on_every_regional_host() {
    let kinds = CrmKinds::HUBSPOT;
    assert_eq!(
        kinds.deal_link(HUBSPOT_DEAL),
        kinds.deal_link("https://app-eu1.hubspot.com/contacts/7/record/0-3/31")
    );
}

#[test]
fn another_port_of_a_hubspot_host_is_another_deal() {
    let kinds = CrmKinds::HUBSPOT;
    assert_ne!(
        kinds.deal_link(HUBSPOT_DEAL),
        kinds.deal_link("https://app.hubspot.com:444/contacts/7/record/0-3/31")
    );
    assert_ne!(
        kinds.deal_link(HUBSPOT_DEAL),
        kinds.deal_link("http://app.hubspot.com/contacts/7/record/0-3/31")
    );
}

#[test]
fn a_source_without_a_link_rule_keeps_its_whole_link() {
    assert_ne!(
        OTHER.deal_link("https://crm.example/deal?id=31"),
        OTHER.deal_link("https://crm.example/deal?id=32")
    );
    assert_ne!(
        OTHER.deal_link(HUBSPOT_DEAL),
        OTHER.deal_link("https://app-eu1.hubspot.com/contacts/7/record/0-3/31")
    );
    assert_eq!(
        OTHER.deal_link("https://crm.example/deal?id=31"),
        OTHER.deal_link("https://crm.example/deal?id=31")
    );
}

#[test]
fn an_opaque_key_is_kept_as_it_is() {
    for kinds in [CrmKinds::HUBSPOT, OTHER] {
        assert_ne!(
            kinds.deal_link("alpha:deals:31"),
            kinds.deal_link("beta:deals:31")
        );
    }
}
