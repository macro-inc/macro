use super::*;
use std::sync::Mutex;

#[derive(Default)]
struct FakeGateway {
    calls: Mutex<Vec<String>>,
    fail_at: Option<usize>,
}

impl FakeGateway {
    fn call(&self, name: &str, user: &str) -> Result<(), Report> {
        let mut calls = self.calls.lock().unwrap();
        calls.push(format!("{name}:{user}"));
        if self.fail_at == Some(calls.len()) {
            return Err(rootcause::report!("injected cleanup failure"));
        }
        Ok(())
    }
}

impl UserDeletionGateway for FakeGateway {
    async fn delete_scheduled_actions(&self, user: &MacroUserIdStr<'static>) -> Result<(), Report> {
        self.call("actions", user.as_ref())
    }
    async fn delete_agent_sessions(&self, user: &MacroUserIdStr<'static>) -> Result<(), Report> {
        self.call("sessions", user.as_ref())
    }
    async fn delete_connections(&self, user: &MacroUserIdStr<'static>) -> Result<(), Report> {
        self.call("connections", user.as_ref())
    }
    async fn delete_agent_mailbox(&self, user: &MacroUserIdStr<'static>) -> Result<(), Report> {
        self.call("mailbox", user.as_ref())
    }
    async fn leave_teams(&self, user: &MacroUserIdStr<'static>) -> Result<(), Report> {
        self.call("teams", user.as_ref())
    }
    async fn delete_items(&self, user: &MacroUserIdStr<'static>) -> Result<(), Report> {
        self.call("items", user.as_ref())
    }
    async fn delete_onboarding(&self, user: &MacroUserIdStr<'static>) -> Result<(), Report> {
        self.call("onboarding", user.as_ref())
    }
    async fn delete_contacts(&self, user: &MacroUserIdStr<'static>) -> Result<(), Report> {
        self.call("contacts", user.as_ref())
    }
    async fn delete_profile(&self, user: &MacroUserIdStr<'static>, _: &Uuid) -> Result<(), Report> {
        self.call("profile", user.as_ref())
    }
    async fn delete_billing_customer(&self, _: &Uuid) -> Result<(), Report> {
        self.call("customer", "")
    }
    async fn delete_account(&self, _: &Uuid) -> Result<(), Report> {
        self.call("account", "")
    }
}

fn users() -> Vec<MacroUserIdStr<'static>> {
    ["a@example.com", "b@example.com"]
        .into_iter()
        .map(|email| MacroUserIdStr::try_from_email(email).unwrap())
        .collect()
}

fn expected_calls() -> Vec<String> {
    let mut expected = Vec::new();
    for user in users() {
        for step in [
            "actions",
            "sessions",
            "connections",
            "mailbox",
            "teams",
            "items",
            "onboarding",
            "contacts",
            "profile",
        ] {
            expected.push(format!("{step}:{user}"));
        }
    }
    expected.push("customer:".into());
    expected.push("account:".into());
    expected
}

#[tokio::test]
async fn all_profiles_are_cleaned_before_the_account_is_deleted() {
    let gateway = FakeGateway::default();
    delete_user_data(&gateway, &Uuid::now_v7(), &users())
        .await
        .unwrap();
    assert_eq!(*gateway.calls.lock().unwrap(), expected_calls());
}

#[tokio::test]
async fn every_failure_stops_deletion_without_erasing_retry_state() {
    let expected = expected_calls();
    for fail_at in 1..=expected.len() {
        let gateway = FakeGateway {
            fail_at: Some(fail_at),
            ..Default::default()
        };
        assert!(
            delete_user_data(&gateway, &Uuid::now_v7(), &users())
                .await
                .is_err()
        );
        assert_eq!(*gateway.calls.lock().unwrap(), expected[..fail_at]);
    }
}

#[tokio::test]
async fn retry_after_profiles_are_gone_still_deletes_the_account() {
    let gateway = FakeGateway::default();
    delete_user_data(&gateway, &Uuid::now_v7(), &[])
        .await
        .unwrap();
    assert_eq!(*gateway.calls.lock().unwrap(), ["customer:", "account:"]);
}

#[tokio::test]
async fn profiles_sharing_a_canonical_id_are_deleted_once() {
    let gateway = FakeGateway::default();
    let user = MacroUserIdStr::try_from("macro|E@example.com".to_owned()).unwrap();
    let same_user = MacroUserIdStr::try_from("macro|e@example.com".to_owned()).unwrap();

    delete_user_data(&gateway, &Uuid::now_v7(), &[user, same_user])
        .await
        .unwrap();

    let calls = gateway.calls.lock().unwrap();
    assert_eq!(
        *calls,
        [
            "actions:macro|e@example.com",
            "sessions:macro|e@example.com",
            "connections:macro|e@example.com",
            "mailbox:macro|e@example.com",
            "teams:macro|e@example.com",
            "items:macro|e@example.com",
            "onboarding:macro|e@example.com",
            "contacts:macro|e@example.com",
            "profile:macro|e@example.com",
            "customer:",
            "account:",
        ]
    );
}
