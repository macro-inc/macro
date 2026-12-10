use super::helpers::{insert_company_alias, insert_contact_alias};
use crate::companies_repo::CompaniesRepositoryImpl;
use crm_core::{
    association::{CrmAssociation, CrmRecordAssociation},
    companies_repo::CompaniesRepository,
    contact_listing::CrmContactListScope,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

const VIEWER: &str = "macro|viewer@test.com";
fn id(value: u128) -> Uuid {
    Uuid::from_u128(value)
}
async fn resolve(
    repo: &CompaniesRepositoryImpl,
    scope: CrmContactListScope<'_>,
    record: CrmAssociation,
) -> Option<CrmRecordAssociation> {
    repo.resolve_association(scope, record).await.unwrap()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/contact_listing.sql")
)]
async fn company_covers_every_contact_the_viewer_may_see(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool);
    let viewer = || CrmContactListScope::Viewer(VIEWER);
    // Admin of team 11 sees the hidden contact 1008.
    assert_eq!(
        resolve(&repo, viewer(), CrmAssociation::Company(id(101))).await,
        Some(CrmRecordAssociation::company(
            id(101),
            [1001, 1004, 1008, 1010, 1011].map(id).to_vec()
        ))
    );
    // A plain member of team 12 does not see hidden contact 1007.
    assert_eq!(
        resolve(&repo, viewer(), CrmAssociation::Company(id(102))).await,
        Some(CrmRecordAssociation::company(
            id(102),
            [1002, 1005].map(id).to_vec()
        ))
    );
    // An admin may target a hidden company.
    assert_eq!(
        resolve(&repo, viewer(), CrmAssociation::Company(id(105))).await,
        Some(CrmRecordAssociation::company(id(105), vec![id(1006)]))
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/contact_listing.sql")
)]
async fn an_old_id_resolves_to_the_company_it_was_merged_into(pool: PgPool) {
    let (into_visible, into_foreign) = (Uuid::now_v7(), Uuid::now_v7());
    insert_company_alias(&pool, into_visible, id(101)).await;
    insert_company_alias(&pool, into_foreign, id(103)).await;
    let repo = CompaniesRepositoryImpl::new(pool);
    let viewer = || CrmContactListScope::Viewer(VIEWER);
    let team = || CrmContactListScope::Team {
        team_id: id(11),
        include_hidden: true,
    };

    for (old_id, company) in [(into_visible, id(101)), (into_foreign, id(103))] {
        let (old_id, company) = (
            CrmAssociation::Company(old_id),
            CrmAssociation::Company(company),
        );
        assert_eq!(
            resolve(&repo, viewer(), old_id).await,
            resolve(&repo, viewer(), company).await,
        );
        assert_eq!(
            resolve(&repo, team(), old_id).await,
            resolve(&repo, team(), company).await,
        );
    }
    let resolved = resolve(&repo, viewer(), CrmAssociation::Company(into_visible)).await;
    assert_eq!(resolved.unwrap().company_ids, [id(101)]);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/contact_listing.sql")
)]
async fn invisible_records_do_not_resolve(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool);
    let viewer = || CrmContactListScope::Viewer(VIEWER);
    for record in [
        // The viewer is not in team 14.
        CrmAssociation::Company(id(104)),
        CrmAssociation::Contact(id(1003)),
        // Hidden from a plain member of team 12.
        CrmAssociation::Contact(id(1007)),
        // Unknown ids.
        CrmAssociation::Company(id(999)),
        CrmAssociation::Contact(id(9999)),
    ] {
        assert_eq!(resolve(&repo, viewer(), record).await, None, "{record:?}");
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/contact_listing.sql")
)]
async fn contact_covers_only_itself(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool);
    assert_eq!(
        resolve(
            &repo,
            CrmContactListScope::Viewer(VIEWER),
            CrmAssociation::Contact(id(1002))
        )
        .await,
        Some(CrmRecordAssociation::contact(id(1002)))
    );
    // Admins see a contact under a hidden company.
    assert_eq!(
        resolve(
            &repo,
            CrmContactListScope::Viewer(VIEWER),
            CrmAssociation::Contact(id(1006))
        )
        .await,
        Some(CrmRecordAssociation::contact(id(1006)))
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/contact_listing.sql")
)]
async fn an_old_id_resolves_to_the_contact_it_was_merged_into(pool: PgPool) {
    let (into_visible, into_foreign, into_hidden) =
        (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    insert_contact_alias(&pool, into_visible, id(1002)).await;
    insert_contact_alias(&pool, into_foreign, id(1003)).await;
    insert_contact_alias(&pool, into_hidden, id(1007)).await;
    let repo = CompaniesRepositoryImpl::new(pool);
    let viewer = || CrmContactListScope::Viewer(VIEWER);
    let team = |include_hidden| CrmContactListScope::Team {
        team_id: id(12),
        include_hidden,
    };

    for (old_id, contact) in [
        (into_visible, id(1002)),
        (into_foreign, id(1003)),
        (into_hidden, id(1007)),
    ] {
        let (old_id, contact) = (
            CrmAssociation::Contact(old_id),
            CrmAssociation::Contact(contact),
        );
        assert_eq!(
            resolve(&repo, viewer(), old_id).await,
            resolve(&repo, viewer(), contact).await,
        );
        for include_hidden in [false, true] {
            assert_eq!(
                resolve(&repo, team(include_hidden), old_id).await,
                resolve(&repo, team(include_hidden), contact).await,
            );
        }
    }
    assert_eq!(
        resolve(&repo, viewer(), CrmAssociation::Contact(into_visible)).await,
        Some(CrmRecordAssociation::contact(id(1002)))
    );
    assert_eq!(
        resolve(&repo, team(true), CrmAssociation::Contact(into_hidden)).await,
        Some(CrmRecordAssociation::contact(id(1007)))
    );
    assert_eq!(
        resolve(&repo, viewer(), CrmAssociation::Contact(into_foreign)).await,
        None
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/contact_listing.sql")
)]
async fn team_scope_is_restricted_to_its_team(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool);
    let team = |include_hidden| CrmContactListScope::Team {
        team_id: id(12),
        include_hidden,
    };
    assert_eq!(
        resolve(&repo, team(false), CrmAssociation::Company(id(102))).await,
        Some(CrmRecordAssociation::company(
            id(102),
            [1002, 1005].map(id).to_vec()
        ))
    );
    assert_eq!(
        resolve(&repo, team(true), CrmAssociation::Company(id(102))).await,
        Some(CrmRecordAssociation::company(
            id(102),
            [1002, 1005, 1007].map(id).to_vec()
        ))
    );
    assert_eq!(
        resolve(&repo, team(false), CrmAssociation::Contact(id(1007))).await,
        None
    );
    assert_eq!(
        resolve(&repo, team(true), CrmAssociation::Company(id(101))).await,
        None
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/contact_listing.sql")
)]
async fn legacy_email_settings_do_not_hide_associated_records(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    for remove_settings in [false, true] {
        if remove_settings {
            sqlx::query!("DELETE FROM team_crm_settings WHERE team_id = $1", id(13))
                .execute(&pool)
                .await
                .unwrap();
        }
        // Team 13's legacy flag is false, then its settings row is absent.
        // Neither state requires a mailbox or email contribution consent.
        for team_scope in [false, true] {
            let scope = || {
                if team_scope {
                    CrmContactListScope::Team {
                        team_id: id(13),
                        include_hidden: false,
                    }
                } else {
                    CrmContactListScope::Viewer(VIEWER)
                }
            };
            assert_eq!(
                resolve(&repo, scope(), CrmAssociation::Company(id(103))).await,
                Some(CrmRecordAssociation::company(id(103), vec![id(1009)]))
            );
            assert_eq!(
                resolve(&repo, scope(), CrmAssociation::Contact(id(1009))).await,
                Some(CrmRecordAssociation::contact(id(1009)))
            );
        }
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/contact_listing.sql")
)]
async fn activity_preserves_duplicates_without_consent_and_excludes_hidden(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    sqlx::query!(
        "INSERT INTO crm_domains (company_id, team_id, domain) VALUES ($1, $2, 'EXAMPLE.com')",
        id(101),
        id(11)
    )
    .execute(&pool)
    .await
    .unwrap();
    let scope = repo
        .resolve_activity(CrmContactListScope::Viewer(VIEWER))
        .await
        .unwrap();
    assert_eq!(scope.company_ids, vec![id(101), id(102), id(103)]);
    assert_eq!(
        scope.contact_ids,
        [1001, 1002, 1004, 1005, 1009, 1010, 1011].map(id)
    );
    assert_eq!(scope.domains, vec!["example.com"]);
    assert!(scope.addresses.contains(&"pat@example.com".to_string()));
    assert!(
        !scope
            .addresses
            .contains(&"hidden-admin@example.com".to_string())
    );
    assert!(
        !scope
            .addresses
            .contains(&"hidden-parent@example.com".to_string())
    );
    assert!(
        scope
            .addresses
            .contains(&"disabled@example.com".to_string())
    );

    let team = repo
        .resolve_activity(CrmContactListScope::Team {
            team_id: id(12),
            include_hidden: true,
        })
        .await
        .unwrap();
    assert_eq!(team.company_ids, vec![id(102)]);
    assert_eq!(team.contact_ids, [1002, 1005].map(id));
    assert!(
        repo.resolve_activity(CrmContactListScope::Viewer("macro|stranger@test.com"))
            .await
            .unwrap()
            .company_ids
            .is_empty()
    );
    assert_eq!(
        repo.resolve_activity(CrmContactListScope::Team {
            team_id: id(13),
            include_hidden: true,
        })
        .await
        .unwrap()
        .company_ids,
        vec![id(103)]
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/contact_listing.sql")
)]
async fn activity_returns_every_address_of_visible_contacts(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    // A visible contact without a company, in team 11.
    sqlx::query!(
        r#"INSERT INTO crm_contacts (id, team_id, email, first_interaction, last_interaction)
           VALUES ($1, $2, 'lin@personal.example.com', now(), now())"#,
        id(2001),
        id(11)
    )
    .execute(&pool)
    .await
    .unwrap();
    // Second addresses: a company contact (1004), the company-less contact,
    // a hidden contact (1008) and a contact under a hidden company (1006).
    for (contact, address) in [
        (1004, "lone1.personal@personal.example.com"),
        (2001, "lin@other.example.com"),
        (1008, "hidden-admin.personal@personal.example.com"),
        (1006, "hidden-parent.personal@personal.example.com"),
    ] {
        sqlx::query!(
            "INSERT INTO crm_contact_emails (contact_id, email) VALUES ($1, $2)",
            id(contact),
            address
        )
        .execute(&pool)
        .await
        .unwrap();
    }

    for scope in [
        CrmContactListScope::Viewer(VIEWER),
        CrmContactListScope::Team {
            team_id: id(11),
            include_hidden: true,
        },
    ] {
        let activity = repo.resolve_activity(scope).await.unwrap();
        for address in [
            "lone1@example.com",
            "lone1.personal@personal.example.com",
            "lin@personal.example.com",
            "lin@other.example.com",
        ] {
            assert!(
                activity.addresses.contains(&address.to_string()),
                "{address}"
            );
        }
        for address in [
            "hidden-admin@example.com",
            "hidden-admin.personal@personal.example.com",
            "hidden-parent@example.com",
            "hidden-parent.personal@personal.example.com",
        ] {
            assert!(
                !activity.addresses.contains(&address.to_string()),
                "{address}"
            );
        }
        assert!(activity.contact_ids.contains(&id(2001)));
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/contact_listing.sql")
)]
async fn associations_and_activity_exclude_other_members_private_records_and_private_child_contacts(
    pool: PgPool,
) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let priv_owner = "macro|assoc-priv-owner@example.com";
    let uid = Uuid::now_v7();
    sqlx::query("INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, 'assoc-priv-owner@example.com', $3)")
        .bind(uid)
        .bind(priv_owner)
        .bind(format!("cus_{uid}"))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, 'assoc-priv-owner@example.com', $2)"#)
        .bind(priv_owner)
        .bind(uid)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO team_user (team_id, user_id, team_role, crm_access) VALUES ($1, $2, 'member', TRUE)")
        .bind(id(11))
        .bind(priv_owner)
        .execute(&pool)
        .await
        .unwrap();
    // Promote VIEWER to owner so archive privileges cannot mask a privacy bypass.
    sqlx::query("UPDATE team_user SET team_role = 'owner', crm_access = TRUE WHERE team_id = $1 AND user_id = $2")
        .bind(id(11))
        .bind(VIEWER)
        .execute(&pool)
        .await
        .unwrap();

    // Private child contact under Team company 101.
    let priv_child = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO crm_contacts (id, team_id, company_id, email, visibility, user_id, first_interaction, last_interaction)
         VALUES ($1, $2, $3, 'priv-child@example.com', 'private', $4, now(), now())",
    )
    .bind(priv_child)
    .bind(id(11))
    .bind(id(101))
    .bind(priv_owner)
    .execute(&pool)
    .await
    .unwrap();

    // Private company + child contact + retired alias.
    let priv_co = Uuid::now_v7();
    let retired_priv_co = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO crm_companies (id, team_id, email_sync, visibility, user_id, first_interaction, last_interaction)
         VALUES ($1, $2, TRUE, 'private', $3, now(), now())",
    )
    .bind(priv_co)
    .bind(id(11))
    .bind(priv_owner)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO crm_domains (id, company_id, team_id, domain) VALUES ($1, $2, $3, 'priv-assoc.example.com')",
    )
    .bind(Uuid::now_v7())
    .bind(priv_co)
    .bind(id(11))
    .execute(&pool)
    .await
    .unwrap();
    let merge_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO crm_merges (id, team_id, user_id, record_type, request_key, request_fingerprint, survivor_id, source_ids, result)
         VALUES ($1, $2, $3, 'company', $4, 'fp', $5, ARRAY[$6]::uuid[], '{}'::jsonb)",
    )
    .bind(merge_id)
    .bind(id(11))
    .bind(priv_owner)
    .bind(Uuid::now_v7())
    .bind(priv_co)
    .bind(retired_priv_co)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO crm_company_aliases (retired_id, company_id, merge_id) VALUES ($1, $2, $3)",
    )
    .bind(retired_priv_co)
    .bind(priv_co)
    .bind(merge_id)
    .execute(&pool)
    .await
    .unwrap();

    let inherited_contact = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO crm_contacts (id, team_id, company_id, email, first_interaction, last_interaction)
         VALUES ($1, $2, $3, 'inherited@priv-assoc.example.com', now(), now())",
    )
    .bind(inherited_contact)
    .bind(id(11))
    .bind(priv_co)
    .execute(&pool)
    .await
    .unwrap();

    // Private owner sees private child on Team company, private company (including via alias),
    // inherited contact, and all of them in resolve_activity.
    let owner_team_co = repo
        .resolve_association(
            CrmContactListScope::Viewer(priv_owner),
            CrmAssociation::Company(id(101)),
        )
        .await
        .unwrap()
        .unwrap();
    assert!(owner_team_co.contact_ids.contains(&priv_child));
    assert!(
        repo.resolve_association(
            CrmContactListScope::Viewer(priv_owner),
            CrmAssociation::Company(retired_priv_co),
        )
        .await
        .unwrap()
        .is_some()
    );
    assert!(
        repo.resolve_association(
            CrmContactListScope::Viewer(priv_owner),
            CrmAssociation::Contact(inherited_contact),
        )
        .await
        .unwrap()
        .is_some()
    );
    let owner_activity = repo
        .resolve_activity(CrmContactListScope::Viewer(priv_owner))
        .await
        .unwrap();
    assert!(owner_activity.company_ids.contains(&priv_co));
    assert!(owner_activity.contact_ids.contains(&priv_child));
    assert!(owner_activity.contact_ids.contains(&inherited_contact));
    assert!(
        owner_activity
            .domains
            .contains(&"priv-assoc.example.com".to_string())
    );
    assert!(
        owner_activity
            .addresses
            .contains(&"priv-child@example.com".to_string())
    );

    // Admin viewer and Team-scoped bot never see private child contacts, private companies, or inherited contacts.
    for scope in [
        CrmContactListScope::Viewer(VIEWER),
        CrmContactListScope::Team {
            team_id: id(11),
            include_hidden: true,
        },
    ] {
        let team_co_assoc = repo
            .resolve_association(scope, CrmAssociation::Company(id(101)))
            .await
            .unwrap()
            .unwrap();
        assert!(!team_co_assoc.contact_ids.contains(&priv_child));

        for cid in [priv_co, retired_priv_co] {
            assert!(
                repo.resolve_association(scope, CrmAssociation::Company(cid))
                    .await
                    .unwrap()
                    .is_none()
            );
        }
        for ctid in [priv_child, inherited_contact] {
            assert!(
                repo.resolve_association(scope, CrmAssociation::Contact(ctid))
                    .await
                    .unwrap()
                    .is_none()
            );
        }
        let activity = repo.resolve_activity(scope).await.unwrap();
        assert!(!activity.company_ids.contains(&priv_co));
        assert!(!activity.contact_ids.contains(&priv_child));
        assert!(!activity.contact_ids.contains(&inherited_contact));
        assert!(
            !activity
                .domains
                .contains(&"priv-assoc.example.com".to_string())
        );
        assert!(
            !activity
                .addresses
                .contains(&"priv-child@example.com".to_string())
        );
        assert!(
            !activity
                .addresses
                .contains(&"inherited@priv-assoc.example.com".to_string())
        );
    }
}
