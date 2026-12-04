use std::sync::{Arc, Mutex};

use contacts::domain::models::contact::{Contact, ContactId};
use contacts::domain::models::people::{NamedPeopleQuery, PeopleSearchLimit, PersonMatch};
use contacts::domain::ports::PeopleNamingService;
use macro_user_id::user_id::{MacroUserId, MacroUserIdStr};
use rootcause::Report;

use super::ContactsPeopleNames;
use crate::domain::operator_names::SearchPeopleNames;

fn user(id: &'static str) -> MacroUserIdStr<'static> {
    MacroUserIdStr(MacroUserId::parse_from_str(id).unwrap().lowercase())
}

/// A directory that answers every read with the same people, and says what
/// it was asked.
#[derive(Default)]
struct Directory {
    people: Vec<&'static str>,
    asked: Mutex<Vec<(String, u32)>>,
}

impl PeopleNamingService for Directory {
    async fn people_named(
        &self,
        viewer: MacroUserIdStr<'_>,
        query: &NamedPeopleQuery,
        limit: PeopleSearchLimit,
    ) -> Result<Vec<PersonMatch>, Report> {
        self.asked
            .lock()
            .unwrap()
            .push((query.text().to_string(), u32::from(limit.get())));
        Ok(self
            .people
            .iter()
            .map(|id| PersonMatch {
                contact: Contact {
                    id: ContactId::for_viewer(&viewer, &user(id)),
                    user_id: user(id),
                    name: None,
                    lists: Vec::new(),
                },
                is_teammate: false,
                is_agent: false,
            })
            .collect())
    }
}

#[tokio::test]
async fn a_name_reaches_the_people_the_directory_names_each_once() {
    let directory = Arc::new(Directory {
        people: vec![
            "macro|Ana@Example.com",
            "macro|anabel@example.com",
            "macro|ana@example.com",
        ],
        ..Directory::default()
    });
    let names = ContactsPeopleNames(directory.clone());

    let people = names
        .people_named(user("macro|viewer@example.com"), "Ana", 20)
        .await
        .unwrap();

    assert_eq!(
        people,
        ["macro|ana@example.com", "macro|anabel@example.com"]
    );
    assert_eq!(*directory.asked.lock().unwrap(), [("Ana".to_string(), 20)]);
}

#[tokio::test]
async fn text_that_names_nobody_reads_nothing() {
    let directory = Arc::new(Directory {
        people: vec!["macro|ana@example.com"],
        ..Directory::default()
    });
    let names = ContactsPeopleNames(directory.clone());

    for text in ["ana@example.com", "macro|ana@example.com", "!!"] {
        let people = names
            .people_named(user("macro|viewer@example.com"), text, 20)
            .await
            .unwrap();
        assert!(people.is_empty(), "{text}");
    }
    assert!(directory.asked.lock().unwrap().is_empty());
}
