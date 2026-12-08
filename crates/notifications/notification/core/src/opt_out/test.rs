use super::*;
use cowlike::CowLike;
use std::sync::{Arc, Mutex};

#[derive(Debug, PartialEq, Eq)]
enum Write {
    MuteAll(String),
    UnmuteAll(String),
    UnsubscribeEmail(String),
}

#[derive(Clone, Default)]
struct FakeRepository(Arc<Mutex<Vec<Write>>>);

impl FakeRepository {
    fn writes(&self) -> Vec<Write> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

impl OptOutRepository for FakeRepository {
    async fn mute_all(&self, user: MacroUserIdStr<'_>) -> Result<(), Report> {
        self.0
            .lock()
            .unwrap()
            .push(Write::MuteAll(user.as_ref().to_owned()));
        Ok(())
    }

    async fn unmute_all(&self, user: MacroUserIdStr<'_>) -> Result<(), Report> {
        self.0
            .lock()
            .unwrap()
            .push(Write::UnmuteAll(user.as_ref().to_owned()));
        Ok(())
    }

    async fn unsubscribe_email(&self, email: Email<Lowercase<'_>>) -> Result<(), Report> {
        self.0
            .lock()
            .unwrap()
            .push(Write::UnsubscribeEmail(email.as_ref().to_owned()));
        Ok(())
    }
}

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

#[tokio::test]
async fn mutes_and_unmutes_only_the_authenticated_user() {
    let repository = FakeRepository::default();
    let service = OptOutService::new(repository.clone());

    service
        .mute_all(user("macro|alice@example.com"))
        .await
        .unwrap();
    service
        .unmute_all(user("macro|alice@example.com"))
        .await
        .unwrap();

    assert_eq!(
        repository.writes(),
        vec![
            Write::MuteAll("macro|alice@example.com".to_owned()),
            Write::UnmuteAll("macro|alice@example.com".to_owned()),
        ]
    );
}

#[tokio::test]
async fn unsubscribes_the_users_own_address_lowercased() {
    let repository = FakeRepository::default();
    let service = OptOutService::new(repository.clone());

    service
        .unsubscribe_email(user("macro|Alice.Smith@Example.COM"))
        .await
        .unwrap();

    assert_eq!(
        repository.writes(),
        vec![Write::UnsubscribeEmail(
            "alice.smith@example.com".to_owned()
        )]
    );
}
