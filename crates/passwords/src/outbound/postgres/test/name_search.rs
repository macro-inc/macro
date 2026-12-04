use super::*;

/// Items named `names` in the fixture's team, besides its own item.
async fn named(repository: &PgRepository, record: &Record, names: &[&str]) {
    for name in names {
        let mut item = record.clone();
        item.metadata.id = ItemId(Uuid::now_v7());
        item.metadata.name = (*name).into();
        item.revision = 0;
        repository.save(&item, None).await.expect("item");
    }
}

fn names(records: &[Record]) -> Vec<String> {
    records
        .iter()
        .map(|record| record.metadata.name.clone())
        .collect()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_search_finds_a_name_it_misspells_or_holds_and_ranks_containing_first(pool: PgPool) {
    let (repository, actor, record) = folder_fixture(pool).await;
    let team = record.metadata.team_id;
    named(
        &repository,
        &record,
        &["Google", "GitHub", "Gmail backup", "Stripe"],
    )
    .await;

    // A typo, and a name inside a longer search.
    assert_eq!(
        names(&repository.list(&actor, team, "gogle").await.expect("typo")),
        ["Google"]
    );
    assert_eq!(
        names(
            &repository
                .list(&actor, team, "google acct")
                .await
                .expect("longer")
        ),
        ["Google"]
    );
    // A name that contains the search ranks before one that only resembles it.
    let found = names(&repository.list(&actor, team, "gmail").await.expect("gmail"));
    assert_eq!(found.first().map(String::as_str), Some("Gmail backup"));
    // Unrelated searches still find nothing, and an empty one lists all, newest first.
    assert!(
        repository
            .list(&actor, team, "zzqx")
            .await
            .expect("none")
            .is_empty()
    );
    assert_eq!(
        names(&repository.list(&actor, team, "").await.expect("all")),
        [
            "Stripe",
            "Gmail backup",
            "GitHub",
            "Google",
            "literal %_\\ Login"
        ]
    );
}
