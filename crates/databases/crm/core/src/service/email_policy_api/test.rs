use super::*;

fn rules(include: Vec<EmailInclusionRule>) -> EmailRuleSet {
    EmailRuleSet {
        schema_version: 1,
        include,
    }
}

fn domain(domain: &str) -> EmailInclusionRule {
    EmailInclusionRule::Domain {
        domain: domain.into(),
    }
}

fn address(address: &str) -> EmailInclusionRule {
    EmailInclusionRule::Address {
        address: address.into(),
    }
}

fn facts(mailbox_domains: &[&str]) -> EmailRuleTargetFacts {
    EmailRuleTargetFacts {
        mailbox_domains: mailbox_domains.iter().map(|d| (*d).to_owned()).collect(),
        ..Default::default()
    }
}

fn refused(rule: EmailInclusionRule, mailbox_domains: &[&str], mailbox: &str) -> bool {
    matches!(
        validate_targets(rules(vec![rule]), facts(mailbox_domains), mailbox),
        Err(CrmError::InvalidRequest(_))
    )
}

const PERSONAL: &str = "gmail.com";

#[test]
fn a_rule_naming_colleagues_at_a_team_mailbox_domain_is_refused() {
    let team = ["ourco.example", "eu.branch.example"];
    let mailbox = "me@ourco.example";
    assert!(refused(domain("eu.branch.example"), &team, mailbox));
    assert!(refused(domain("x.eu.branch.example"), &team, mailbox));
    assert!(refused(domain("branch.example"), &team, mailbox));
    assert!(refused(address("lee@eu.branch.example"), &team, mailbox));
    assert!(refused(address("lee@x.eu.branch.example"), &team, mailbox));
}

#[test]
fn a_rule_naming_the_mailbox_s_own_company_is_refused() {
    let mailbox = "me@eu.ourco.example";
    assert!(refused(domain("eu.ourco.example"), &[], mailbox));
    assert!(refused(domain("ourco.example"), &[], mailbox));
    assert!(refused(address("sam@eu.ourco.example"), &[], mailbox));
    assert!(refused(address(mailbox), &[], mailbox));
}

#[test]
fn other_companies_and_people_on_personal_providers_pass() {
    let own = format!("me@{PERSONAL}");
    let team = ["ourco.example", "branch.example", PERSONAL];
    let validated = validate_targets(
        rules(vec![
            domain("acme.example"),
            domain("abranch.example"),
            address(&format!("pat@{PERSONAL}")),
            address(&own),
        ]),
        facts(&team),
        &own,
    )
    .expect("no rule names a colleague");
    assert_eq!(validated.rules.include.len(), 4);
    let index = validated
        .rules
        .include
        .iter()
        .position(|rule| rule == &address(&own))
        .expect("the own address stays");
    assert_eq!(validated.broad_rule_indices, vec![index]);
}
