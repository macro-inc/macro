use item_filters::ast::crm_contact::CrmContactLiteral;

use super::*;

/// The web's `defineQueryFilters` output for a CRM-only list: every other
/// target pinned to a nil ID, CRM filters left to the caller.
fn crm_only() -> EntityFilterAst {
    let mut ast = excluded_deferred_partitions();
    excluded_non_document_local_partitions(&mut ast);
    ast.document_filter = Some(Arc::new(Expr::val(DocumentLiteral::Id(Uuid::nil()))));
    ast.crm_company_filter = None;
    ast
}

fn people(filter: Expr<CrmContactLiteral>) -> EntityFilterAst {
    let mut ast = crm_only();
    ast.crm_company_filter = Some(Arc::new(Expr::val(CrmCompanyLiteral::Id(Uuid::nil()))));
    ast.crm_contact_filter = Some(Arc::new(filter));
    ast
}

fn sorted(sort: SoupIndexSort, direction: SortDirection, limit: u16) -> SoupFlatRequest {
    SoupFlatRequest {
        sort,
        direction,
        limit,
        has_cursor: false,
    }
}

fn supported(ast: &EntityFilterAst, request: SoupFlatRequest) -> IndexQuery {
    match properties::compile_soup(ast, request).unwrap() {
        LocalCompileOutcome::Supported(query) => query.as_query().clone(),
        LocalCompileOutcome::Unsupported(reason) => panic!("fell back: {reason:?}"),
    }
}

fn unsupported(ast: &EntityFilterAst, request: SoupFlatRequest) -> UnsupportedReason {
    match properties::compile_soup(ast, request).unwrap() {
        LocalCompileOutcome::Supported(query) => panic!("compiled {query:?}"),
        LocalCompileOutcome::Unsupported(reason) => reason,
    }
}

fn hidden(value: bool) -> PredicateExpr {
    PredicateExpr::Exact {
        attribute: crate::crm::hidden(),
        value: ExactValue::new([u8::from(value)]).unwrap(),
    }
}

fn id(value: u128) -> PredicateExpr {
    PredicateExpr::Exact {
        attribute: vocabulary::id(),
        value: ExactValue::new(Uuid::from_u128(value).as_bytes()).unwrap(),
    }
}

#[test]
fn quick_access_companies_compile_to_visible_companies_by_viewed_updated() {
    let query = supported(
        &crm_only(),
        sorted(SoupIndexSort::ViewedUpdated, SortDirection::Desc, 500),
    );
    assert_eq!(query.profile, vocabulary::profile_v6());
    assert_eq!(
        query.partitions,
        vec![PartitionPredicate {
            partition: crate::crm::company_partition(),
            predicate: hidden(false),
        }]
    );
    assert_eq!(query.sort_attribute, crate::crm::viewed_updated());
    assert_eq!(query.limit, 500);
}

#[test]
fn company_tabs_match_the_server_hidden_and_id_rules() {
    let mut ast = crm_only();
    ast.crm_company_filter = Some(Arc::new(Expr::val(CrmCompanyLiteral::Hidden(false))));
    assert_eq!(
        supported(&ast, request()).partitions[0].predicate,
        hidden(false)
    );

    // A nil ID beside a real one is still one ID list to the server.
    ast.crm_company_filter = Some(Arc::new(Expr::and(
        Expr::val(CrmCompanyLiteral::Id(Uuid::nil())),
        Expr::val(CrmCompanyLiteral::Id(Uuid::from_u128(1))),
    )));
    assert_eq!(
        supported(&ast, request()).partitions[0].predicate,
        PredicateExpr::And(
            Box::new(PredicateExpr::Or(Box::new(id(0)), Box::new(id(1)))),
            Box::new(hidden(false)),
        )
    );

    // IDs under And are one list with the hidden value, as the server reads them.
    ast.crm_company_filter = Some(Arc::new(Expr::and(
        Expr::or(
            Expr::val(CrmCompanyLiteral::Id(Uuid::from_u128(1))),
            Expr::val(CrmCompanyLiteral::Id(Uuid::from_u128(2))),
        ),
        Expr::val(CrmCompanyLiteral::Hidden(false)),
    )));
    assert_eq!(
        supported(&ast, request()).partitions[0].predicate,
        PredicateExpr::And(
            Box::new(PredicateExpr::Or(Box::new(id(1)), Box::new(id(2)))),
            Box::new(hidden(false)),
        )
    );

    for filter in [
        // Exact-ID lookups without hidden resolve archived companies for team
        // admins on the server, so they stay on the network path.
        Expr::val(CrmCompanyLiteral::Id(Uuid::from_u128(1))),
        Expr::or(
            Expr::val(CrmCompanyLiteral::Id(Uuid::from_u128(1))),
            Expr::val(CrmCompanyLiteral::Id(Uuid::from_u128(2))),
        ),
        // Hidden companies are listed only for team admins.
        Expr::val(CrmCompanyLiteral::Hidden(true)),
        Expr::and(
            Expr::val(CrmCompanyLiteral::Id(Uuid::nil())),
            Expr::val(CrmCompanyLiteral::Hidden(true)),
        ),
        // The server lists no companies for these; stay on the network.
        Expr::is_not(Expr::val(CrmCompanyLiteral::Hidden(true))),
        Expr::and(
            Expr::val(CrmCompanyLiteral::Hidden(true)),
            Expr::val(CrmCompanyLiteral::Hidden(false)),
        ),
        Expr::or(
            Expr::val(CrmCompanyLiteral::Id(Uuid::from_u128(1))),
            Expr::val(CrmCompanyLiteral::Hidden(false)),
        ),
        // Text matching the index does not reproduce.
        Expr::and(
            Expr::val(CrmCompanyLiteral::Hidden(false)),
            Expr::val(CrmCompanyLiteral::Search("acme".to_owned())),
        ),
    ] {
        ast.crm_company_filter = Some(Arc::new(filter));
        assert_eq!(
            unsupported(&ast, request()),
            UnsupportedReason::Literal("crmCompany")
        );
    }

    // Nil IDs alone are how the server reads "no companies".
    for filter in [
        Expr::val(CrmCompanyLiteral::Id(Uuid::nil())),
        Expr::or(
            Expr::val(CrmCompanyLiteral::Id(Uuid::nil())),
            Expr::val(CrmCompanyLiteral::Id(Uuid::nil())),
        ),
        Expr::and(
            Expr::val(CrmCompanyLiteral::Id(Uuid::nil())),
            Expr::val(CrmCompanyLiteral::Hidden(false)),
        ),
    ] {
        ast.crm_company_filter = Some(Arc::new(filter));
        assert_eq!(crate::crm::compile(&ast, request()).unwrap(), None);
    }
}

#[test]
fn company_lists_need_a_descending_first_page_the_server_does_not_widen() {
    let ast = crm_only();
    assert_eq!(
        unsupported(
            &ast,
            sorted(SoupIndexSort::UpdatedAt, SortDirection::Asc, 20)
        ),
        UnsupportedReason::Sort
    );
    assert_eq!(
        unsupported(
            &ast,
            sorted(SoupIndexSort::UpdatedAt, SortDirection::Desc, 19)
        ),
        UnsupportedReason::Literal("crm_company_limit")
    );
    // The server's upper clamp is the index's own limit.
    assert!(matches!(
        properties::compile_soup(
            &ast,
            sorted(SoupIndexSort::UpdatedAt, SortDirection::Desc, 501)
        ),
        Err(CompileError::Validation(ValidationError::Limit(501)))
    ));
    assert_eq!(
        unsupported(
            &ast,
            sorted(SoupIndexSort::Unsupported, SortDirection::Desc, 20)
        ),
        UnsupportedReason::Sort
    );
    let mut cursor = request();
    cursor.has_cursor = true;
    assert_eq!(unsupported(&ast, cursor), UnsupportedReason::Cursor);
}

#[test]
fn long_company_id_lists_stay_balanced_or_fall_back() {
    let ids = |count: u128| {
        Expr::and(
            (1..=count)
                .map(|value| Expr::val(CrmCompanyLiteral::Id(Uuid::from_u128(value))))
                .reduce(Expr::or)
                .unwrap(),
            Expr::val(CrmCompanyLiteral::Hidden(false)),
        )
    };
    let mut ast = crm_only();
    ast.crm_company_filter = Some(Arc::new(ids(512)));
    supported(&ast, request());
    ast.crm_company_filter = Some(Arc::new(ids(513)));
    assert_eq!(
        unsupported(&ast, request()),
        UnsupportedReason::Literal("crmCompany")
    );
}

#[test]
fn people_tab_compiles_visible_contacts_by_latest_interaction() {
    let ast = people(Expr::val(CrmContactLiteral::Hidden(false)));
    let query = supported(
        &ast,
        sorted(SoupIndexSort::UpdatedAt, SortDirection::Desc, 100),
    );
    assert_eq!(query.partitions.len(), 1);
    assert_eq!(
        query.partitions[0].partition,
        crate::crm::contact_partition()
    );
    assert_eq!(query.partitions[0].predicate, hidden(false));
    assert_eq!(query.sort_attribute, vocabulary::updated_at());
    assert_eq!(query.sort_direction, SortDirection::Desc);

    // In any other order a contact the server hides behind a later one with
    // the same email can sort ahead of it, so the window cannot drop it.
    for request in [
        sorted(SoupIndexSort::UpdatedAt, SortDirection::Asc, 100),
        sorted(SoupIndexSort::CreatedAt, SortDirection::Desc, 100),
        sorted(SoupIndexSort::ViewedUpdated, SortDirection::Desc, 100),
    ] {
        assert_eq!(unsupported(&ast, request), UnsupportedReason::Sort);
    }
    // The server clamps contact pages to 1..=500, the index's own bounds.
    for limit in [0, 501] {
        assert!(matches!(
            properties::compile_soup(
                &ast,
                sorted(SoupIndexSort::UpdatedAt, SortDirection::Desc, limit)
            ),
            Err(CompileError::Validation(ValidationError::Limit(found))) if found == limit
        ));
    }

    let team = Uuid::from_u128(7);
    let company = Uuid::from_u128(8);
    let query = supported(
        &people(Expr::and(
            Expr::val(CrmContactLiteral::TeamId(team)),
            Expr::is_not(Expr::val(CrmContactLiteral::CompanyId(company))),
        )),
        sorted(SoupIndexSort::UpdatedAt, SortDirection::Desc, 100),
    );
    assert_eq!(
        query.partitions[0].predicate,
        PredicateExpr::And(
            Box::new(PredicateExpr::And(
                Box::new(PredicateExpr::Exact {
                    attribute: crate::crm::team_id(),
                    value: ExactValue::new(team.as_bytes()).unwrap(),
                }),
                Box::new(PredicateExpr::Not(Box::new(PredicateExpr::Exact {
                    attribute: crate::crm::company_id(),
                    value: ExactValue::new(company.as_bytes()).unwrap(),
                }))),
            )),
            // No visibility literal: the server lists visible contacts only.
            Box::new(hidden(false)),
        )
    );
}

#[test]
fn contact_shapes_the_index_cannot_match_stay_on_the_network() {
    for filter in [
        // ID-only lists keep hidden contacts and skip email deduplication.
        Expr::val(CrmContactLiteral::Id(Uuid::from_u128(1))),
        Expr::or(
            Expr::val(CrmContactLiteral::Id(Uuid::from_u128(1))),
            Expr::val(CrmContactLiteral::Id(Uuid::from_u128(2))),
        ),
        // Admin-only and non-conjunctive visibility.
        Expr::val(CrmContactLiteral::Hidden(true)),
        Expr::or(
            Expr::val(CrmContactLiteral::Hidden(false)),
            Expr::val(CrmContactLiteral::TeamId(Uuid::from_u128(1))),
        ),
        Expr::is_not(Expr::val(CrmContactLiteral::Hidden(false))),
        // Text matching the index does not reproduce.
        Expr::and(
            Expr::val(CrmContactLiteral::Hidden(false)),
            Expr::val(CrmContactLiteral::Search("ada".to_owned())),
        ),
        Expr::val(CrmContactLiteral::Email("ada@example.com".to_owned())),
    ] {
        assert_eq!(
            unsupported(&people(filter), request()),
            UnsupportedReason::Literal("crmContact")
        );
    }
}

#[test]
fn crm_lists_require_every_other_partition_proven_empty() {
    // Companies and contacts together.
    let mut ast = people(Expr::val(CrmContactLiteral::Hidden(false)));
    ast.crm_company_filter = None;
    assert_eq!(
        unsupported(&ast, request()),
        UnsupportedReason::Partition("crm")
    );

    // A locally indexed partition left open.
    let mut ast = crm_only();
    ast.document_filter = None;
    assert_eq!(
        unsupported(&ast, request()),
        UnsupportedReason::Partition("crm")
    );

    // A deferred partition left open.
    let mut ast = crm_only();
    ast.email_filter.tree = None;
    assert_eq!(
        unsupported(&ast, request()),
        UnsupportedReason::Partition("email")
    );

    let mut ast = crm_only();
    ast.properties_filter = Some(Arc::new(Expr::val(PropertiesLiteral {
        property_definition_id: Uuid::from_u128(3),
        entity_type: None,
        value: PropertyMatchValue::SelectOption(Uuid::from_u128(4)),
    })));
    assert_eq!(
        unsupported(&ast, request()),
        UnsupportedReason::GlobalProperties
    );
}

#[test]
fn lists_without_crm_records_compile_as_before() {
    let ast = excluded_deferred_partitions();
    assert_eq!(crate::crm::compile(&ast, request()).unwrap(), None);
    assert_eq!(
        unsupported(
            &ast,
            sorted(SoupIndexSort::ViewedUpdated, SortDirection::Desc, 20)
        ),
        UnsupportedReason::Sort
    );
}
