//! Email in the CRM: the threads a team's members hold with a company's
//! domain or one contact's address, as the company and contact pages list
//! them, and the contacts the CRM learns from the mail.

#![expect(
    clippy::disallowed_methods,
    reason = "the scenario seeds a team and its CRM rows, which the services not started here would create"
)]

use std::time::Duration;

use email_e2e::{
    DEFAULT_TIMEOUT, Inbox, Mail, Provider, Report, Stack, StackOptions, User, eventually,
};
use reqwest::Method;
use serde_json::{Value, json};
use uuid::Uuid;

/// The company's domain. The CRM keeps nobody under a reserved name such
/// as `.test`, so this is one a company could have.
const COMPANY: &str = "acme.com";

/// The domain of a second company, which a scenario may add to the team's
/// CRM.
const OTHER_COMPANY: &str = "globex.com";

/// A team of the two users with `COMPANY` among its CRM companies, each
/// member sharing their primary inbox's mail with the team.
async fn seed_team(stack: &Stack, members: &[(&User, &Inbox)]) -> Result<(), Report> {
    let team = Uuid::now_v7();
    let company = Uuid::now_v7();
    let db = stack.db();
    sqlx::query("INSERT INTO team (id, name, owner_id) VALUES ($1, 'Sellers', $2)")
        .bind(team)
        .bind(members[0].0.macro_id())
        .execute(db)
        .await?;
    for (index, (user, _)) in members.iter().enumerate() {
        sqlx::query(
            "INSERT INTO team_user (user_id, team_id, team_role) VALUES ($1, $2, $3::team_role)",
        )
        .bind(user.macro_id())
        .bind(team)
        .bind(if index == 0 { "owner" } else { "member" })
        .execute(db)
        .await?;
    }
    sqlx::query(
        "INSERT INTO crm_companies (id, team_id, email_sync, first_interaction, last_interaction) \
         VALUES ($1, $2, TRUE, now(), now())",
    )
    .bind(company)
    .bind(team)
    .execute(db)
    .await?;
    sqlx::query("INSERT INTO crm_domains (company_id, team_id, domain) VALUES ($1, $2, $3)")
        .bind(company)
        .bind(team)
        .bind(COMPANY)
        .execute(db)
        .await?;
    for (user, primary) in members {
        sqlx::query(
            "INSERT INTO crm_email_consent (team_id, user_id, link_id, enabled) \
             VALUES ($1, $2, $3, TRUE)",
        )
        .bind(team)
        .bind(user.macro_id())
        .bind(primary.link_id())
        .execute(db)
        .await?;
    }
    Ok(())
}

/// The email threads the company page lists for `domain`, as `user`: the
/// answer's status and the threads' names with their owners.
async fn company_threads(
    user: &User,
    domain: &str,
) -> Result<(u16, Vec<(String, String)>), Report> {
    let answer = user
        .email_list_page(
            &json!({ "ecd": [domain], "emailView": "all", "limit": 100 }),
            None,
        )
        .await?;
    let mut threads: Vec<(String, String)> = answer.json["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["tag"] == "emailThread")
        .map(|item| {
            let text = |field: &str| item["data"][field].as_str().unwrap_or_default().to_owned();
            (text("name"), text("ownerId"))
        })
        .collect();
    threads.sort_unstable();
    Ok((answer.status, threads))
}

/// The page's email rows as the web app reads them over GraphQL.
const CRM_EMAIL_PAGE: &str = "query($input: SoupInput!) {
  user { soup(input: $input) { items {
    __typename
    ... on GraphqlSoupEmailThread { name ownerId }
  } } }
}";

/// Mail in any direction with `value` (`{\"domain\": ..}` or
/// `{\"complete\": ..}`), as the web app's translator writes it.
fn any_direction(value: &Value) -> Value {
    let leaf = |direction: &str| json!({ "literal": { direction: value } });
    json!({ "or": {
        "left": { "or": { "left": leaf("sender"), "right": leaf("cc") } },
        "right": { "or": { "left": leaf("bcc"), "right": leaf("recipient") } },
    } })
}

/// The email rows a CRM page lists over GraphQL for `scope`
/// (`{"domains": [..]}` or `{"addresses": [..]}`), with the scope's tree sent
/// beside it as the web app sends it: the threads' names and owners.
async fn graphql_crm_threads(user: &User, scope: Value) -> Result<Vec<(String, String)>, Report> {
    let tree = scope["domains"]
        .as_array()
        .map(|domains| (domains, "domain"))
        .or_else(|| {
            scope["addresses"]
                .as_array()
                .map(|addresses| (addresses, "complete"))
        })
        .and_then(|(values, kind)| {
            values
                .iter()
                .map(|value| any_direction(&json!({ kind: value })))
                .reduce(|left, right| json!({ "or": { "left": left, "right": right } }))
        });
    let read = user
        .graphql(
            CRM_EMAIL_PAGE,
            &json!({ "input": { "initial": {
                "limit": 100,
                "expand": true,
                "emailView": "ALL",
                "filters": { "emailFilter": { "crmScope": scope, "tree": tree } },
            } } }),
        )
        .await?;
    let mut threads: Vec<(String, String)> = read["user"]["soup"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["__typename"] == "GraphqlSoupEmailThread")
        .map(|item| {
            let text = |field: &str| item[field].as_str().unwrap_or_default().to_owned();
            (text("name"), text("ownerId"))
        })
        .collect();
    threads.sort_unstable();
    Ok(threads)
}

/// A company's page lists each conversation the team has with it once, from
/// the members' primary inboxes only; a domain the team's CRM does not know
/// lists nothing, and a scope that is not a domain is refused. When this
/// fails a conversation two teammates are on shows twice, mail from a
/// member's other inbox is shown to the team, or a bad scope lists mail.
async fn company_page_lists_each_team_conversation_once(provider: Provider) -> Result<(), Report> {
    let stack = Stack::start_with(StackOptions {
        document_storage: true,
        ..StackOptions::default()
    })
    .await?;
    let ada = stack.user("ada").await?;
    let bob = stack.user("bob").await?;
    let ada_primary = ada.link(provider, ada.email()).await?;
    let ada_other = ada.link(provider, "ada.private@example.com").await?;
    let bob_primary = bob.link(provider, bob.email()).await?;
    seed_team(&stack, &[(&ada, &ada_primary), (&bob, &bob_primary)]).await?;

    let shared = Mail {
        to: Some(format!("{}, {}", ada.email(), bob.email())),
        message_id: Some(format!("renewal-1@{COMPANY}")),
        ..Mail::new(
            &format!("Carol <carol@{COMPANY}>"),
            "Renewal",
            "Shall we renew?",
        )
    };
    ada_primary.deliver(&shared)?;
    bob_primary.deliver(&shared)?;
    bob_primary.deliver(&Mail::new(
        &format!("Carol <carol@{COMPANY}>"),
        "Invoice",
        "Attached.",
    ))?;
    ada_primary.deliver(&Mail::new(
        "Dave <dave@other.test>",
        "Unrelated",
        "Not a company of ours.",
    ))?;
    // A teammate's mail outside the scope: the scope's tree restricts every
    // member's mailbox, not only the viewer's.
    bob_primary.deliver(&Mail::new(
        "Dave <dave@other.test>",
        "Elsewhere",
        "Not a company of ours either.",
    ))?;
    ada_other.deliver(&Mail::new(
        &format!("Carol <carol@{COMPANY}>"),
        "Private",
        "Between us.",
    ))?;
    ada_primary.wait_for_preview("inbox", "Renewal").await?;
    bob_primary.wait_for_preview("inbox", "Renewal").await?;
    bob_primary.wait_for_preview("inbox", "Invoice").await?;
    ada_other.wait_for_preview("inbox", "Private").await?;
    ada_primary.wait_for_preview("inbox", "Unrelated").await?;
    bob_primary.wait_for_preview("inbox", "Elsewhere").await?;

    let (status, threads) = company_threads(&ada, COMPANY).await?;
    assert_eq!(status, 200);
    assert_eq!(
        threads,
        [
            ("Invoice".to_owned(), bob.macro_id().to_owned()),
            ("Renewal".to_owned(), ada.macro_id().to_owned()),
        ],
        "one row per conversation, the viewer's own copy first, primaries only"
    );
    assert_eq!(
        graphql_crm_threads(&ada, json!({ "domains": [COMPANY] })).await?,
        threads,
        "the web app's GraphQL read lists what REST lists"
    );

    let (status, threads) = company_threads(&ada, "other.test").await?;
    assert_eq!((status, threads), (200, Vec::new()));
    assert_eq!(
        graphql_crm_threads(&ada, json!({ "domains": ["other.test"] })).await?,
        Vec::new()
    );
    let (status, threads) = company_threads(&ada, "not a domain").await?;
    assert_eq!((status, threads), (400, Vec::new()));

    stack.finish().await
}

#[tokio::test(flavor = "multi_thread")]
async fn gmail_company_page_lists_each_team_conversation_once() -> Result<(), Report> {
    company_page_lists_each_team_conversation_once(Provider::Gmail).await
}

#[tokio::test(flavor = "multi_thread")]
async fn outlook_company_page_lists_each_team_conversation_once() -> Result<(), Report> {
    company_page_lists_each_team_conversation_once(Provider::Outlook).await
}

/// The team's CRM contact with this address as `user` sees it, or null
/// when the CRM has none.
async fn contact(user: &User, address: &str) -> Result<Value, Report> {
    let found = user
        .document_storage_request(
            Method::GET,
            &format!("/crm/contacts/by-email?email={address}"),
            None,
        )
        .await?
        .ok()?;
    Ok(found["contact"].clone())
}

/// Waits until the team's CRM has a contact with this address.
async fn wait_for_contact(user: &User, address: &str) -> Result<Value, Report> {
    eventually(
        &format!("the CRM to have the contact {address}"),
        DEFAULT_TIMEOUT,
        async || {
            let contact = contact(user, address).await?;
            Ok((!contact.is_null()).then_some(contact))
        },
    )
    .await
}

/// The email threads a contact's page lists for `address`, as `user`: the
/// answer's status and the threads' names.
async fn contact_threads(user: &User, address: &str) -> Result<(u16, Vec<String>), Report> {
    let answer = user
        .email_list_page(
            &json!({ "eca": [address], "emailView": "all", "limit": 100 }),
            None,
        )
        .await?;
    let mut threads: Vec<String> = answer.json["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["tag"] == "emailThread")
        .map(|item| item["data"]["name"].as_str().unwrap_or_default().to_owned())
        .collect();
    threads.sort_unstable();
    Ok((answer.status, threads))
}

/// A mail written to a CRM contact leaves through the provider, and the
/// contact's page lists the mail exchanged with that address, sent and
/// received, and nobody else's. When this fails a contact's page is empty,
/// or shows the mail of everyone at the contact's company.
async fn a_contacts_page_lists_the_mail_exchanged_with_them(
    provider: Provider,
) -> Result<(), Report> {
    let stack = Stack::start_with(StackOptions {
        document_storage: true,
        ..StackOptions::default()
    })
    .await?;
    let ada = stack.user("ada").await?;
    let bob = stack.user("bob").await?;
    let ada_primary = ada.link(provider, ada.email()).await?;
    let bob_primary = bob.link(provider, bob.email()).await?;
    seed_team(&stack, &[(&ada, &ada_primary), (&bob, &bob_primary)]).await?;
    let carol = format!("carol@{COMPANY}");
    let dave = format!("dave@{COMPANY}");

    ada_primary.deliver(&Mail::new(
        &format!("Carol <{carol}>"),
        "Renewal",
        "Shall we renew?",
    ))?;
    ada_primary.deliver(&Mail::new(
        &format!("Dave <{dave}>"),
        "Invoice",
        "Attached.",
    ))?;
    // A teammate's mail with someone else must stay off the contact's page.
    bob_primary.deliver(&Mail::new(
        "Erin <erin@other.test>",
        "Elsewhere",
        "Not this contact.",
    ))?;
    ada_primary.wait_for_preview("inbox", "Renewal").await?;
    ada_primary.wait_for_preview("inbox", "Invoice").await?;
    bob_primary.wait_for_preview("inbox", "Elsewhere").await?;
    // A page exists for an address once the CRM knows it as a contact.
    wait_for_contact(&ada, &carol).await?;
    wait_for_contact(&ada, &dave).await?;

    let sent = ada_primary
        .send(&json!({
            "subject": "Proposal",
            "to": [{ "email": carol, "name": "Carol" }],
            "body_text": "Our offer is attached.",
        }))
        .await?;
    assert_eq!(sent["to"][0]["email"], carol.as_str(), "{sent}");
    ada_primary.wait_for_preview("sent", "Proposal").await?;
    let at_provider = ada_primary
        .wait_for_provider_message(
            "the mail to the contact in the sender's mailbox",
            |message| {
                message.subject == "Proposal"
                    && !message
                        .labels
                        .iter()
                        .any(|label| label == "DRAFT" || label.eq_ignore_ascii_case("drafts"))
            },
        )
        .await?;
    assert!(!at_provider.in_inbox, "{at_provider:?}");

    let (status, threads) = contact_threads(&ada, &carol).await?;
    assert_eq!(status, 200);
    assert_eq!(threads, ["Proposal", "Renewal"]);
    let graphql = graphql_crm_threads(&ada, json!({ "addresses": [carol] })).await?;
    assert_eq!(
        graphql
            .into_iter()
            .map(|(name, _)| name)
            .collect::<Vec<_>>(),
        threads,
        "the web app's GraphQL read lists what REST lists"
    );
    let (status, threads) = contact_threads(&ada, &dave).await?;
    assert_eq!((status, threads), (200, vec!["Invoice".to_owned()]));

    stack.finish().await
}

#[tokio::test(flavor = "multi_thread")]
async fn gmail_a_contacts_page_lists_the_mail_exchanged_with_them() -> Result<(), Report> {
    a_contacts_page_lists_the_mail_exchanged_with_them(Provider::Gmail).await
}

#[tokio::test(flavor = "multi_thread")]
async fn outlook_a_contacts_page_lists_the_mail_exchanged_with_them() -> Result<(), Report> {
    a_contacts_page_lists_the_mail_exchanged_with_them(Provider::Outlook).await
}

/// A team of an owner (Ada), a plain member (Bob) and an admin (Cy). Dave
/// at the company is a contact the team has hidden, and Erin is a contact
/// of another company the team has hidden. A plain member lists none of
/// the teammates' threads either of them is on, on the company's page or
/// on a colleague's (Carol's) page, and still lists the other threads and
/// those of their own inbox; the owner and the admin list them all. When
/// this fails a member lists threads that the CRM does not let them open.
async fn a_member_lists_no_teammate_thread_with_a_hidden_contact(
    provider: Provider,
) -> Result<(), Report> {
    let stack = Stack::start_with(StackOptions {
        document_storage: true,
        ..StackOptions::default()
    })
    .await?;
    let ada = stack.user("ada").await?;
    let bob = stack.user("bob").await?;
    let cy = stack.user("cy").await?;
    let ada_primary = ada.link(provider, ada.email()).await?;
    let bob_primary = bob.link(provider, bob.email()).await?;
    let cy_primary = cy.link(provider, cy.email()).await?;
    seed_team(
        &stack,
        &[
            (&ada, &ada_primary),
            (&bob, &bob_primary),
            (&cy, &cy_primary),
        ],
    )
    .await?;
    sqlx::query("UPDATE team_user SET team_role = 'admin' WHERE user_id = $1")
        .bind(cy.macro_id())
        .execute(stack.db())
        .await?;
    let team = team_of(&stack, &ada).await?;
    let other_company = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO crm_companies (id, team_id, email_sync, first_interaction, last_interaction) \
         VALUES ($1, $2, TRUE, now(), now())",
    )
    .bind(other_company)
    .bind(team)
    .execute(stack.db())
    .await?;
    sqlx::query("INSERT INTO crm_domains (company_id, team_id, domain) VALUES ($1, $2, $3)")
        .bind(other_company)
        .bind(team)
        .bind(OTHER_COMPANY)
        .execute(stack.db())
        .await?;
    let carol = format!("carol@{COMPANY}");
    let dave = format!("dave@{COMPANY}");
    let erin = format!("erin@{OTHER_COMPANY}");

    // Dave and Erin write first, so the CRM knows them before they are
    // copied.
    ada_primary.deliver(&Mail::new(
        &format!("Dave <{dave}>"),
        "Introduction",
        "Carol asked me to write.",
    ))?;
    ada_primary.deliver(&Mail::new(
        &format!("Erin <{erin}>"),
        "Hello",
        "We work with Carol.",
    ))?;
    wait_for_contact(&ada, &dave).await?;
    wait_for_contact(&ada, &erin).await?;
    ada_primary.deliver(&Mail {
        cc: Some(format!("Dave <{dave}>")),
        ..Mail::new(&format!("Carol <{carol}>"), "Renewal", "Shall we renew?")
    })?;
    ada_primary.deliver(&Mail {
        cc: Some(format!("Erin <{erin}>")),
        ..Mail::new(&format!("Carol <{carol}>"), "Pricing", "Our prices.")
    })?;
    ada_primary.deliver(&Mail::new(
        &format!("Carol <{carol}>"),
        "Invoice",
        "Attached.",
    ))?;
    bob_primary.deliver(&Mail {
        cc: Some(format!("Dave <{dave}>")),
        ..Mail::new(&format!("Carol <{carol}>"), "Follow-up", "Any news?")
    })?;
    for subject in ["Introduction", "Renewal", "Pricing", "Invoice"] {
        ada_primary.wait_for_preview("inbox", subject).await?;
    }
    bob_primary.wait_for_preview("inbox", "Follow-up").await?;
    wait_for_contact(&ada, &carol).await?;
    sqlx::query("UPDATE crm_contacts SET hidden = TRUE WHERE team_id = $1 AND email = $2")
        .bind(team)
        .bind(&dave)
        .execute(stack.db())
        .await?;
    sqlx::query("UPDATE crm_companies SET hidden = TRUE WHERE id = $1")
        .bind(other_company)
        .execute(stack.db())
        .await?;

    let held = |subject: &str, owner: &User| (subject.to_owned(), owner.macro_id().to_owned());
    let everything = vec![
        held("Follow-up", &bob),
        held("Introduction", &ada),
        held("Invoice", &ada),
        held("Pricing", &ada),
        held("Renewal", &ada),
    ];
    for reader in [&ada, &cy] {
        assert_eq!(
            company_threads(reader, COMPANY).await?,
            (200, everything.clone()),
            "an owner or admin lists every thread with the company"
        );
        assert_eq!(
            contact_threads(reader, &carol).await?,
            (
                200,
                ["Follow-up", "Invoice", "Pricing", "Renewal"]
                    .map(String::from)
                    .to_vec()
            ),
            "an owner or admin lists every thread with the contact"
        );
    }
    assert_eq!(
        company_threads(&bob, COMPANY).await?,
        (200, vec![held("Follow-up", &bob), held("Invoice", &ada)]),
        "a member lists their own threads and the teammates' without a hidden contact"
    );
    assert_eq!(
        contact_threads(&bob, &carol).await?,
        (200, ["Follow-up", "Invoice"].map(String::from).to_vec()),
        "a member lists their own threads and the teammates' without a hidden contact"
    );

    stack.finish().await
}

#[tokio::test(flavor = "multi_thread")]
async fn gmail_a_member_lists_no_teammate_thread_with_a_hidden_contact() -> Result<(), Report> {
    a_member_lists_no_teammate_thread_with_a_hidden_contact(Provider::Gmail).await
}

#[tokio::test(flavor = "multi_thread")]
async fn outlook_a_member_lists_no_teammate_thread_with_a_hidden_contact() -> Result<(), Report> {
    a_member_lists_no_teammate_thread_with_a_hidden_contact(Provider::Outlook).await
}

/// How many times the CRM names the inbox as where it learned of the
/// contact with this address.
async fn sources(stack: &Stack, inbox: &Inbox, address: &str) -> Result<i64, Report> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM crm_contact_sources s \
         JOIN crm_contact_emails e ON e.contact_id = s.contact_id \
         WHERE s.link_id = $1 AND e.email = $2",
    )
    .bind(inbox.link_id())
    .bind(address)
    .fetch_one(stack.db())
    .await?)
}

/// How long a deletion at the provider may take to show: Outlook looks for
/// a message it cannot find twice more before it gives it up.
const DELETION_SETTLES: Duration = Duration::from_secs(240);

/// A team's two members with their primary inboxes, on a stack that serves
/// the CRM's routes.
async fn team_of_two(provider: Provider) -> Result<(Stack, User, User, Inbox), Report> {
    let stack = Stack::start_with(StackOptions {
        document_storage: true,
        ..StackOptions::default()
    })
    .await?;
    let ada = stack.user("ada").await?;
    let bob = stack.user("bob").await?;
    let ada_primary = ada.link(provider, ada.email()).await?;
    let bob_primary = bob.link(provider, bob.email()).await?;
    seed_team(&stack, &[(&ada, &ada_primary), (&bob, &bob_primary)]).await?;
    Ok((stack, ada, bob, ada_primary))
}

/// Someone at a company the team tracks who writes to a member becomes a
/// contact of the team's CRM, once, however much they write. When this
/// fails the CRM never learns who the team corresponds with, or lists a
/// correspondent twice.
async fn a_correspondent_joins_the_crm_once(provider: Provider) -> Result<(), Report> {
    let (stack, ada, bob, ada_primary) = team_of_two(provider).await?;
    let carol = format!("carol@{COMPANY}");
    let dave = format!("dave@{COMPANY}");
    assert_eq!(contact(&ada, &carol).await?, Value::Null);

    let first = ada_primary.deliver(&Mail::new(
        &format!("Carol <{carol}>"),
        "Renewal",
        "Shall we renew?",
    ))?;
    ada_primary.wait_for_preview("inbox", "Renewal").await?;
    let added = wait_for_contact(&ada, &carol).await?;
    assert_eq!(added["email"], carol.as_str(), "{added}");
    assert_eq!(added["name"], "Carol", "{added}");
    assert!(added["companyId"].is_string(), "{added}");
    // A teammate sees the same contact.
    assert_eq!(contact(&bob, &carol).await?["id"], added["id"]);

    // More mail from her, then mail from a colleague of hers: once the
    // colleague is a contact, her second mail has been through the CRM too.
    ada_primary.deliver(&Mail::new(
        &format!("Carol <{carol}>"),
        "Renewal terms",
        "Here they are.",
    ))?;
    ada_primary
        .wait_for_preview("inbox", "Renewal terms")
        .await?;
    ada_primary.deliver(&Mail::new(
        &format!("Dave <{dave}>"),
        "Invoice",
        "Attached.",
    ))?;
    wait_for_contact(&ada, &dave).await?;
    assert_eq!(contact(&ada, &carol).await?["id"], added["id"]);
    assert_eq!(sources(&stack, &ada_primary, &carol).await?, 1);
    // The mail the CRM learned of her from is still in the mailbox.
    assert!(
        ada_primary
            .provider_messages()?
            .iter()
            .any(|message| message.id == first.id && message.in_inbox),
        "the mail is no longer in the provider's inbox"
    );

    stack.finish().await
}

#[tokio::test(flavor = "multi_thread")]
async fn gmail_a_correspondent_joins_the_crm_once() -> Result<(), Report> {
    a_correspondent_joins_the_crm_once(Provider::Gmail).await
}

#[tokio::test(flavor = "multi_thread")]
async fn outlook_a_correspondent_joins_the_crm_once() -> Result<(), Report> {
    a_correspondent_joins_the_crm_once(Provider::Outlook).await
}

/// When a correspondent's mail is deleted from the mailbox the nightly
/// cleanup takes them out of the team's CRM again and leaves the other
/// contacts, and keeps one somebody worked on without the mailbox's
/// source. When this fails the CRM keeps people whose mail is gone, or
/// loses one a member favorited.
async fn a_correspondent_leaves_the_crm_with_their_mail(provider: Provider) -> Result<(), Report> {
    let (stack, ada, _bob, ada_primary) = team_of_two(provider).await?;
    let carol = format!("carol@{COMPANY}");
    let dave = format!("dave@{COMPANY}");
    let erin = format!("erin@{COMPANY}");
    let doomed = ada_primary.deliver(&Mail::new(
        &format!("Carol <{carol}>"),
        "Renewal",
        "Shall we renew?",
    ))?;
    let kept = ada_primary.deliver(&Mail::new(
        &format!("Erin <{erin}>"),
        "Pricing",
        "Here is our offer.",
    ))?;
    ada_primary.deliver(&Mail::new(
        &format!("Dave <{dave}>"),
        "Invoice",
        "Attached.",
    ))?;
    wait_for_contact(&ada, &carol).await?;
    wait_for_contact(&ada, &dave).await?;
    let favorite = wait_for_contact(&ada, &erin).await?;
    ada.document_storage_request(
        Method::POST,
        "/favorites",
        Some(&json!({ "entityType": "crm_contact", "entityId": favorite["id"] })),
    )
    .await?
    .ok()?;

    // Their mail is deleted in the mailbox; the cleanup runs at night, on a
    // message a timer puts on its queue.
    for message in [&doomed, &kept] {
        match provider {
            Provider::Gmail => stack
                .gmail()
                .delete_message(ada_primary.email(), &message.id)?,
            Provider::Outlook => stack
                .outlook()
                .delete_message(ada_primary.email(), &message.id)?,
        }
    }
    assert!(
        ada_primary
            .provider_messages()?
            .iter()
            .all(|message| message.id != doomed.id && message.id != kept.id),
        "the provider still has the deleted mail"
    );
    eventually(
        "the deleted mail to leave every view",
        DELETION_SETTLES,
        async || {
            let left = ada_primary.previews("all").await?;
            Ok(left
                .iter()
                .all(|preview| preview["name"] == "Invoice")
                .then_some(()))
        },
    )
    .await?;
    stack
        .send_to_queue("crm-cleanup", &json!({ "operation": "start_job" }))
        .await?;
    eventually(
        "the cleanup to take the correspondent out of the CRM",
        DEFAULT_TIMEOUT,
        async || Ok(contact(&ada, &carol).await?.is_null().then_some(())),
    )
    .await?;
    eventually(
        "the cleanup to drop the favorited correspondent's source",
        DEFAULT_TIMEOUT,
        async || Ok((sources(&stack, &ada_primary, &erin).await? == 0).then_some(())),
    )
    .await?;
    assert_eq!(
        contact(&ada, &erin).await?["id"],
        favorite["id"],
        "the favorited correspondent stays"
    );
    assert_eq!(sources(&stack, &ada_primary, &carol).await?, 0);
    assert_eq!(sources(&stack, &ada_primary, &dave).await?, 1);
    assert!(!contact(&ada, &dave).await?.is_null());

    stack.finish().await
}

#[tokio::test(flavor = "multi_thread")]
async fn gmail_a_correspondent_leaves_the_crm_with_their_mail() -> Result<(), Report> {
    a_correspondent_leaves_the_crm_with_their_mail(Provider::Gmail).await
}

#[tokio::test(flavor = "multi_thread")]
async fn outlook_a_correspondent_leaves_the_crm_with_their_mail() -> Result<(), Report> {
    a_correspondent_leaves_the_crm_with_their_mail(Provider::Outlook).await
}

/// The team the user is a member of.
async fn team_of(stack: &Stack, user: &User) -> Result<Uuid, Report> {
    Ok(
        sqlx::query_scalar("SELECT team_id FROM team_user WHERE user_id = $1")
            .bind(user.macro_id())
            .fetch_one(stack.db())
            .await?,
    )
}

/// Someone who joins a team brings the people they already correspond with
/// at the team's companies into its CRM: the authentication service asks
/// for it when the member is added, and the scenario stands in for it.
/// When this fails a new member's existing correspondents never show in
/// the team's CRM until they write again.
#[tokio::test(flavor = "multi_thread")]
async fn gmail_a_new_member_brings_their_correspondents_into_the_crm() -> Result<(), Report> {
    let stack = Stack::start_with(StackOptions {
        document_storage: true,
        ..StackOptions::default()
    })
    .await?;
    let ada = stack.user("ada").await?;
    let bob = stack.user("bob").await?;
    let ada_primary = ada.link_gmail().await?;
    let bob_primary = bob.link_gmail().await?;
    let carol = format!("carol@{COMPANY}");

    // The mail is there before there is a team to learn from it.
    ada_primary.deliver(&Mail::new(
        &format!("Carol <{carol}>"),
        "Renewal",
        "Shall we renew?",
    ))?;
    ada_primary.wait_for_preview("inbox", "Renewal").await?;
    seed_team(&stack, &[(&ada, &ada_primary), (&bob, &bob_primary)]).await?;
    assert_eq!(contact(&ada, &carol).await?, Value::Null);

    stack
        .send_to_queue(
            "backfill",
            &json!({ "backfillOperation": {
                "populate_crm_for_user": { "macro_id": ada.macro_id() },
            } }),
        )
        .await?;
    let added = wait_for_contact(&ada, &carol).await?;
    assert_eq!(added["email"], carol.as_str(), "{added}");
    assert_eq!(added["name"], "Carol", "{added}");
    assert_eq!(contact(&bob, &carol).await?["id"], added["id"]);
    assert_eq!(sources(&stack, &ada_primary, &carol).await?, 1);
    assert_eq!(stack.dead_letters("backfill").await?, 0);

    stack.finish().await
}

/// A population an older release queued on the backfill queue still reaches
/// the CRM: during a rolling deploy, workers of the release before CRM
/// population had its own queue still send them there, and the backfill
/// worker moves each onto the population queue. When this fails, mail synced
/// by old workers during a deploy never files its correspondents.
#[tokio::test(flavor = "multi_thread")]
async fn gmail_a_population_left_on_the_backfill_queue_still_reaches_the_crm() -> Result<(), Report>
{
    population_left_on_the_backfill_queue(true).await
}

#[tokio::test(flavor = "multi_thread")]
async fn gmail_a_population_without_live_mail_left_on_backfill_reaches_the_crm()
-> Result<(), Report> {
    population_left_on_the_backfill_queue(false).await
}

async fn population_left_on_the_backfill_queue(live_mail: bool) -> Result<(), Report> {
    let stack = Stack::start_with(StackOptions {
        document_storage: true,
        ..StackOptions::default()
    })
    .await?;
    let ada = stack.user("ada").await?;
    let ada_primary = ada.link_gmail().await?;
    let carol = format!("carol@{COMPANY}");

    // The mail is there before there is a team to learn from it, and the
    // population its sync asked for has found no team and ended: only the
    // forwarded request below can file Carol.
    let handled_before = stack.handled_queue_messages("crm-population.fifo")?;
    ada_primary.deliver(&Mail::new(
        &format!("Carol <{carol}>"),
        "Renewal",
        "Shall we renew?",
    ))?;
    ada_primary.wait_for_preview("inbox", "Renewal").await?;
    eventually(
        "the sync's own population to end",
        Duration::from_secs(120),
        async || {
            Ok(
                (stack.handled_queue_messages("crm-population.fifo")? > handled_before
                    && stack.queue_depth("crm-population.fifo").await? == 0)
                    .then_some(()),
            )
        },
    )
    .await?;
    seed_team(&stack, &[(&ada, &ada_primary)]).await?;
    assert_eq!(contact(&ada, &carol).await?, Value::Null);

    let mut payload = json!({
        "link_id": ada_primary.link_id(),
        "contact_email": carol,
        "contact_name": "Carol",
        "first_at": "2026-01-01T00:00:00Z",
        "last_at": "2026-01-01T00:00:00Z",
        "is_sent": false,
    });
    if live_mail {
        payload["live_mail"] = json!(true);
    }
    stack
        .send_to_queue(
            "backfill",
            &json!({ "backfillOperation": { "populate_crm_contact": payload } }),
        )
        .await?;
    let added = wait_for_contact(&ada, &carol).await?;
    assert_eq!(added["email"], carol.as_str(), "{added}");
    assert_eq!(sources(&stack, &ada_primary, &carol).await?, 1);
    assert_eq!(stack.dead_letters("backfill").await?, 0);
    assert_eq!(stack.dead_letters("crm-population.fifo").await?, 0);

    stack.finish().await
}

/// Someone who leaves a team takes the contacts the CRM learned from their
/// mail alone with them, and leaves those of the other members: the
/// authentication service asks for it when the member is removed, and the
/// scenario stands in for it. When this fails a team keeps reading who a
/// former member corresponds with.
#[tokio::test(flavor = "multi_thread")]
async fn gmail_a_member_who_leaves_takes_their_correspondents_out_of_the_crm() -> Result<(), Report>
{
    let stack = Stack::start_with(StackOptions {
        document_storage: true,
        ..StackOptions::default()
    })
    .await?;
    let ada = stack.user("ada").await?;
    let bob = stack.user("bob").await?;
    let ada_primary = ada.link_gmail().await?;
    let bob_primary = bob.link_gmail().await?;
    seed_team(&stack, &[(&ada, &ada_primary), (&bob, &bob_primary)]).await?;
    let carol = format!("carol@{COMPANY}");
    let dave = format!("dave@{COMPANY}");

    bob_primary.deliver(&Mail::new(
        &format!("Carol <{carol}>"),
        "Renewal",
        "Shall we renew?",
    ))?;
    ada_primary.deliver(&Mail::new(
        &format!("Dave <{dave}>"),
        "Invoice",
        "Attached.",
    ))?;
    wait_for_contact(&ada, &carol).await?;
    wait_for_contact(&ada, &dave).await?;
    assert_eq!(sources(&stack, &bob_primary, &carol).await?, 1);

    // Bob is taken off the team.
    let team = team_of(&stack, &bob).await?;
    sqlx::query("DELETE FROM team_user WHERE user_id = $1 AND team_id = $2")
        .bind(bob.macro_id())
        .bind(team)
        .execute(stack.db())
        .await?;
    stack
        .send_to_queue(
            "backfill",
            &json!({ "backfillOperation": {
                "depopulate_crm_for_user": { "macro_id": bob.macro_id(), "team_id": team },
            } }),
        )
        .await?;
    eventually(
        "the former member's correspondent to leave the CRM",
        DEFAULT_TIMEOUT,
        async || Ok(contact(&ada, &carol).await?.is_null().then_some(())),
    )
    .await?;
    assert_eq!(sources(&stack, &bob_primary, &carol).await?, 0);
    assert_eq!(sources(&stack, &ada_primary, &dave).await?, 1);
    assert!(!contact(&ada, &dave).await?.is_null());
    assert_eq!(stack.dead_letters("backfill").await?, 0);

    stack.finish().await
}
