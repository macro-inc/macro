use clap::Parser;

use super::*;

const COMPUTER: &str = "01930000-0000-7000-8000-0000000000c1";

/// `agents` alone, as the root parses it.
#[derive(Debug, clap::Parser)]
struct Root {
    #[command(subcommand)]
    agents: AgentCommandLine,
}

fn parse(line: &[&str]) -> Result<AgentCommandLine, clap::Error> {
    Root::try_parse_from(std::iter::once("agents").chain(line.iter().copied()))
        .map(|root| root.agents)
}

#[test]
fn list_takes_a_team_or_an_owner_never_both() {
    let team = Uuid::from_u128(5).to_string();
    let AgentCommandLine::List {
        team: by_team,
        owner,
    } = parse(&["list", "--team", &team]).unwrap()
    else {
        panic!("not list");
    };
    assert_eq!(
        list(by_team, owner).unwrap(),
        AgentCommand::List {
            of: AgentsOf::Team {
                team: Uuid::from_u128(5)
            }
        }
    );
    assert!(parse(&["list"]).is_err());
    assert!(parse(&["list", "--team", &team, "--owner", "macro|a@b.c"]).is_err());
}

#[test]
fn an_owner_is_named_by_their_email_or_their_user_id() {
    let owner_of = |typed: &str| {
        let AgentCommandLine::List { team, owner } =
            parse(&["list", "--owner", typed]).map_err(|_| ())?
        else {
            panic!("not list");
        };
        list(team, owner).map_err(|_| ())
    };
    let expected = Ok(AgentCommand::List {
        of: AgentsOf::Owner {
            user_id: "macro|ada@example.com".to_owned(),
        },
    });

    assert_eq!(owner_of("ada@example.com"), expected);
    assert_eq!(owner_of("macro|ada@example.com"), expected);
    assert_eq!(owner_of("Ada@Example.com"), expected);
    assert_eq!(owner_of("ada"), Err(()));
    assert_eq!(owner_of("ada@"), Err(()));
}

#[test]
fn an_agent_is_named_by_its_computer_or_its_user_id() {
    let by_computer: Agent = COMPUTER.parse().unwrap();
    let by_user: Agent = "macro|ada-1@agents.macro.invalid".parse().unwrap();

    assert_eq!(by_computer.0.typed(), COMPUTER);
    assert!(matches!(by_user.0, AgentRef::Agent { .. }));
    assert!("ada".parse::<Agent>().is_err());
}

fn creation(line: &[&str]) -> Result<Creation, ()> {
    let AgentCommandLine::Create {
        owner,
        name,
        team,
        reason,
        job,
        purchase_key,
        ..
    } = parse(line).map_err(|_| ())?
    else {
        panic!("not create");
    };
    Ok(Creation::new(owner, team, name, job, reason, purchase_key))
}

#[test]
fn create_sends_the_owners_user_id_and_a_new_purchase_key() {
    let line = [
        "create",
        "--owner",
        "Ada@Example.com",
        "--name",
        "Scout",
        "--reason",
        "recreate",
    ];
    let first = creation(&line).unwrap();
    let second = creation(&line).unwrap();

    assert_ne!(first.purchase_key, second.purchase_key);
    let purchase_key = first.purchase_key.clone();
    assert_eq!(
        first.command("macro|ada@example.com".to_owned(), true),
        AgentCommand::Create {
            owner: "macro|ada@example.com".to_owned(),
            team: None,
            name: "Scout".to_owned(),
            job_description: String::new(),
            reason: CreationReason::Recreate,
            purchase_key,
            confirm: "macro|ada@example.com".to_owned(),
            dry_run: true,
        }
    );
}

#[test]
fn create_retries_a_purchase_key_and_checks_a_team() {
    let team = Uuid::from_u128(5).to_string();
    let retried = creation(&[
        "create",
        "--owner",
        "macro|ada@example.com",
        "--name",
        "Scout",
        "--team",
        &team,
        "--reason",
        "other",
        "--job",
        "Triage the inbox",
        "--purchase-key",
        "operator-1",
    ])
    .unwrap();

    assert_eq!(retried.purchase_key, "operator-1");
    assert_eq!(retried.team, Some(Uuid::from_u128(5)));
    assert_eq!(retried.job, "Triage the inbox");
    assert_eq!(retried.reason, CreateReason::Other);
}

#[test]
fn create_needs_an_owner_a_name_and_a_reason_from_the_closed_set() {
    assert!(creation(&["create", "--name", "Scout", "--reason", "recreate"]).is_err());
    assert!(creation(&["create", "--owner", "a@b.c", "--reason", "recreate"]).is_err());
    assert!(creation(&["create", "--owner", "a@b.c", "--name", "Scout"]).is_err());
    assert!(
        creation(&[
            "create",
            "--owner",
            "a@b.c",
            "--name",
            "Scout",
            "--reason",
            "seat-ended"
        ])
        .is_err()
    );
    assert!(
        creation(&[
            "create", "--owner", "ada", "--name", "Scout", "--reason", "recreate"
        ])
        .is_err()
    );
}

#[test]
fn remove_needs_a_reason_from_the_closed_set() {
    assert!(parse(&["remove", COMPUTER]).is_err());
    let AgentCommandLine::Remove { dry_run, yes, .. } =
        parse(&["remove", COMPUTER, "--reason", "seat-ended", "--dry-run"]).unwrap()
    else {
        panic!("not remove");
    };
    assert!(dry_run && !yes);
    assert!(parse(&["remove", COMPUTER, "--reason", "the owner asked"]).is_err());
}
