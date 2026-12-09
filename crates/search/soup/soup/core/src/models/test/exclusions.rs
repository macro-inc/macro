use super::*;
use entity_access_core::models::EntityAccessReceipt;
use item_filters::ast::LiteralTree;
use item_filters::ast::channel::{ChannelLiteral, ChannelThreadLiteral};
use item_filters::ast::crm_association::CrmAssociation;
use item_filters::ast::crm_company::CrmCompanyLiteral;
use item_filters::ast::document::DocumentLiteral;
use item_filters::ast::foreign_entity::ForeignEntityLiteral;
use pagination_types::CursorVal;

#[derive(Clone, Copy, Debug)]
enum Leg {
    Email,
    Channel,
    ChannelThread,
    Call,
    CrmCompany,
    ForeignEntity,
}

const LEGS: [Leg; 6] = [
    Leg::Email,
    Leg::Channel,
    Leg::ChannelThread,
    Leg::Call,
    Leg::CrmCompany,
    Leg::ForeignEntity,
];

fn map_ids<T>(tree: &Expr<Uuid>, literal: impl Fn(Uuid) -> T) -> Arc<Expr<T>> {
    Arc::new(tree.collapse_frames(|frame| match frame {
        filter_ast::ExprFrame::And(a, b) => Expr::and(a, b),
        filter_ast::ExprFrame::Or(a, b) => Expr::or(a, b),
        filter_ast::ExprFrame::Not(a) => Expr::is_not(a),
        filter_ast::ExprFrame::Literal(id) => Expr::val(literal(id)),
    }))
}

fn filter_for(leg: Leg, tree: &Expr<Uuid>) -> EntityFilterAst {
    let mut filter = EntityFilterAst::default();
    match leg {
        Leg::Email => filter.email_filter.tree = Some(map_ids(tree, EmailLiteral::ThreadId)),
        Leg::Channel => filter.channel_filter = Some(map_ids(tree, ChannelLiteral::ChannelId)),
        Leg::ChannelThread => {
            filter.channel_thread_filter = Some(map_ids(tree, ChannelThreadLiteral::ThreadId));
        }
        Leg::Call => filter.call_filter = Some(map_ids(tree, CallLiteral::CallId)),
        Leg::CrmCompany => {
            filter.crm_company_filter = Some(map_ids(tree, CrmCompanyLiteral::Id));
        }
        Leg::ForeignEntity => {
            filter.foreign_entity_filter = Some(map_ids(tree, ForeignEntityLiteral::Id));
        }
    }
    filter
}

fn request<T>(filter: T, follow_up: bool) -> SoupRequest<T> {
    let cursor = if follow_up {
        Query::Cursor(CursorWithValAndFilter {
            id: id(2),
            limit: 50,
            val: CursorVal {
                sort_type: SimpleSortMethod::UpdatedAt,
                last_val: chrono::DateTime::from_timestamp(1_700_000_000, 0).unwrap(),
            },
            filter,
        })
    } else {
        Query::Sort(SimpleSortMethod::UpdatedAt, filter)
    };
    SoupRequest {
        soup_type: SoupType::Expanded,
        limit: 50,
        cursor: SoupQuery::Simple(SimpleQueryInner(cursor)),
        sort_direction: SoupSortDirection::Desc,
        user: MacroUserIdStr::parse_from_str("macro|user@test.com").unwrap(),
        email_preview_view: PreviewView::default(),
        link_ids: vec![id(3)],
    }
}

fn team_receipt() -> EntityAccessReceipt<MemberTeamRole> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        MacroUserIdStr::parse_from_str("macro|user@example.com").unwrap(),
        &id(4).to_string(),
        EntityType::Team,
    )
}

fn builds_request(leg: Leg, request: &SoupRequest<Option<EntityFilterAst>>) -> bool {
    match leg {
        Leg::Email => request.build_email_request(None).is_some(),
        Leg::Channel => request.build_comms_request().is_some(),
        Leg::ChannelThread => request.build_comms_thread_request().is_some(),
        Leg::Call => request.build_call_request().is_some(),
        Leg::CrmCompany => request
            .build_crm_company_request(&Some(team_receipt()))
            .is_some(),
        Leg::ForeignEntity => request.build_foreign_entity_query().is_some(),
    }
}

#[test]
fn nil_entity_ids_skip_domain_requests_on_initial_and_cursor_pages() {
    for leg in LEGS {
        for follow_up in [false, true] {
            let req = request(Some(filter_for(leg, &Expr::val(Uuid::nil()))), follow_up);
            assert!(
                !builds_request(leg, &req),
                "excluded {leg:?} must not call its service (follow_up={follow_up})"
            );
        }
    }
}

#[test]
fn legacy_rest_exclusions_skip_requests_after_ast_expansion() {
    let nil = Uuid::nil().to_string();
    let filters: EntityFilters = serde_json::from_value(serde_json::json!({
        "email_filters": { "email_thread_ids": [nil] },
        "channel_filters": { "channel_ids": [nil] },
        "channel_thread_filters": { "thread_ids": [nil] },
        "call_filters": { "call_ids": [nil] },
        "crm_company_filters": { "company_ids": [nil] },
        "foreign_entity_filters": { "ids": [nil] }
    }))
    .unwrap();
    for follow_up in [false, true] {
        let req = request(filters.clone(), follow_up).into_ast().unwrap();
        for leg in LEGS {
            assert!(!builds_request(leg, &req), "excluded REST leg {leg:?}");
        }
    }
}

#[test]
fn absent_filters_and_real_entity_ids_keep_domain_requests() {
    for leg in LEGS {
        for follow_up in [false, true] {
            for filter in [None, Some(filter_for(leg, &Expr::val(id(1))))] {
                assert!(builds_request(leg, &request(filter, follow_up)), "{leg:?}");
            }
        }
    }
}

#[test]
fn exclusion_respects_and_or_and_not_without_dropping_possible_matches() {
    let excluded = Expr::val(Uuid::nil());
    let included = Expr::val(id(1));
    // (tree, other legs, CRM company leg). The CRM leg answers what its query
    // would: the extractor fails closed on a negation and unions `And`ed ids,
    // so only an id list that is all nil is skipped.
    let cases = [
        (Expr::and(excluded.clone(), included.clone()), false, true),
        (Expr::and(included.clone(), excluded.clone()), false, true),
        (Expr::or(excluded.clone(), excluded.clone()), false, false),
        (Expr::or(excluded.clone(), included.clone()), true, true),
        (Expr::or(included.clone(), excluded.clone()), true, true),
        (Expr::is_not(excluded.clone()), true, false),
        (Expr::is_not(included), true, false),
        // Negations are deliberately not simplified: pruning is conservative.
        (Expr::is_not(Expr::is_not(excluded)), true, false),
    ];
    for leg in LEGS {
        for (tree, expected, crm_expected) in &cases {
            let expected = if matches!(leg, Leg::CrmCompany) {
                *crm_expected
            } else {
                *expected
            };
            for follow_up in [false, true] {
                let req = request(Some(filter_for(leg, tree)), follow_up);
                assert_eq!(
                    builds_request(leg, &req),
                    expected,
                    "{leg:?}: {tree:?} (follow_up={follow_up})"
                );
            }
        }
    }
}

#[test]
fn crm_scoped_email_exclusions_preserve_authorization_prechecks() {
    for scope in [
        item_filters::ast::CrmScope::Domains(vec!["example.com".to_string()]),
        item_filters::ast::CrmScope::Addresses(vec!["contact@example.com".to_string()]),
    ] {
        let mut filter = filter_for(Leg::Email, &Expr::val(Uuid::nil()));
        filter.email_filter.crm_scope = Some(scope);
        for follow_up in [false, true] {
            let req = request(Some(filter.clone()), follow_up);
            let email = req
                .build_email_request(None)
                .expect("email service must still validate the CRM scope");
            assert!(email.crm_scope.is_some());
        }
    }
}

#[test]
fn crm_scoped_email_reaches_viewers_without_a_mailbox() {
    let mut req = request(Some(EntityFilterAst::default()), false);
    req.link_ids.clear();
    assert!(req.build_email_request(None).is_none());

    let mut filter = EntityFilterAst::default();
    filter.email_filter.crm_scope = Some(item_filters::ast::CrmScope::Domains(vec![
        "example.com".to_string(),
    ]));
    for follow_up in [false, true] {
        let mut req = request(Some(filter.clone()), follow_up);
        req.link_ids.clear();
        let email = req
            .build_email_request(None)
            .expect("team-contributed CRM email does not need the viewer's mailbox");
        assert!(email.link_ids.is_empty());
        assert!(email.crm_scope.is_some());
    }
}

#[test]
fn exclusion_only_skips_the_targeted_entity_type() {
    for excluded_leg in LEGS {
        let req = request(
            Some(filter_for(excluded_leg, &Expr::val(Uuid::nil()))),
            false,
        );
        let built = LEGS.map(|leg| builds_request(leg, &req));
        assert_eq!(
            built.into_iter().filter(|built| *built).count(),
            LEGS.len() - 1
        );
    }
}

#[test]
fn notified_hydration_legs_also_skip_excluded_entities() {
    for leg in [
        Leg::Email,
        Leg::Channel,
        Leg::ChannelThread,
        Leg::ForeignEntity,
    ] {
        for tree in [Expr::val(Uuid::nil()), Expr::val(id(1))] {
            let expected = matches!(&tree, Expr::Literal(id) if !id.is_nil());
            let filter = Some(filter_for(leg, &tree));
            let mut req = request(None, false);
            req.cursor = SoupQuery::Notified(NotifiedQueryInner(Query::Sort(NotifiedAt, filter)));
            assert_eq!(builds_request(leg, &req), expected, "{leg:?}: {tree:?}");
        }
    }
}

#[test]
fn hidden_crm_company_exclusions_preserve_the_admin_check() {
    for hidden in [true, false] {
        let mut filter = filter_for(Leg::CrmCompany, &Expr::val(Uuid::nil()));
        filter.crm_company_filter = filter.crm_company_filter.map(|ids| {
            Arc::new(Expr::and(
                Arc::unwrap_or_clone(ids),
                Expr::val(CrmCompanyLiteral::Hidden(hidden)),
            ))
        });
        for follow_up in [false, true] {
            let req = request(Some(filter.clone()), follow_up);
            assert_eq!(
                builds_request(Leg::CrmCompany, &req),
                hidden,
                "hidden={hidden} (follow_up={follow_up})"
            );
        }
    }
}

#[test]
fn nil_channel_pins_skip_channel_threads() {
    let filter = |channel: Uuid| EntityFilterAst {
        channel_thread_filter: Some(Arc::new(Expr::val(ChannelThreadLiteral::ChannelId(
            channel,
        )))),
        ..EntityFilterAst::default()
    };
    for follow_up in [false, true] {
        let excluded = request(Some(filter(Uuid::nil())), follow_up);
        assert!(!builds_request(Leg::ChannelThread, &excluded));
        let included = request(Some(filter(id(1))), follow_up);
        assert!(builds_request(Leg::ChannelThread, &included));
    }
}

#[test]
fn channel_directory_pages_are_sorted_bounded_and_leave_channel_threads_out() {
    let no_threads = filter_for(Leg::ChannelThread, &Expr::val(Uuid::nil()));
    for follow_up in [false, true] {
        let page = request(no_threads.clone(), follow_up);
        assert!(page.is_channel_directory_page(), "follow_up={follow_up}");

        let mut largest = request(no_threads.clone(), follow_up);
        largest.limit = CHANNEL_DIRECTORY_PAGE_LIMIT;
        assert!(largest.is_channel_directory_page(), "follow_up={follow_up}");

        let mut too_large = request(no_threads.clone(), follow_up);
        too_large.limit = CHANNEL_DIRECTORY_PAGE_LIMIT + 1;
        assert!(
            !too_large.is_channel_directory_page(),
            "follow_up={follow_up}"
        );

        for threads in [
            EntityFilterAst::default(),
            filter_for(Leg::ChannelThread, &Expr::val(id(1))),
            filter_for(Leg::Channel, &Expr::val(id(1))),
        ] {
            assert!(
                !request(threads.clone(), follow_up).is_channel_directory_page(),
                "{threads:?} (follow_up={follow_up})"
            );
        }
    }

    for cursor in [
        SoupQuery::new_sort_notified(no_threads.clone()),
        SoupQuery::new_sort_touched(no_threads.clone()),
        SoupQuery::new_sort_frecency(Frecency, no_threads.clone()),
    ] {
        let mut page = request(no_threads.clone(), false);
        page.cursor = cursor;
        assert!(!page.is_channel_directory_page());
    }
}

fn directory_page_with_channels(
    channels: Expr<ChannelLiteral>,
    follow_up: bool,
) -> SoupRequest<EntityFilterAst> {
    let mut filter = filter_for(Leg::ChannelThread, &Expr::val(Uuid::nil()));
    filter.channel_filter = Some(Arc::new(channels));
    request(filter, follow_up)
}

fn named(ids: impl IntoIterator<Item = u128>) -> Expr<ChannelLiteral> {
    ids.into_iter()
        .map(|n| Expr::val(ChannelLiteral::ChannelId(id(n))))
        .reduce(Expr::or)
        .expect("at least one id")
}

fn either_participation() -> Expr<ChannelLiteral> {
    Expr::or(
        Expr::val(ChannelLiteral::IsParticipant(true)),
        Expr::val(ChannelLiteral::IsParticipant(false)),
    )
}

#[test]
fn channel_directory_pages_read_newest_first() {
    let no_threads = filter_for(Leg::ChannelThread, &Expr::val(Uuid::nil()));
    for follow_up in [false, true] {
        let mut ascending = request(no_threads.clone(), follow_up);
        ascending.sort_direction = SoupSortDirection::Asc;
        assert!(
            !ascending.is_channel_directory_page(),
            "follow_up={follow_up}"
        );
    }
}

#[test]
fn channel_directory_pages_admit_only_channel_filters_the_request_bounds() {
    let limit = u128::from(CHANNEL_DIRECTORY_PAGE_LIMIT);
    let admitted = [
        // The web's by-id read: named ids, whether joined or not.
        Expr::and(named(1..=3), either_participation()),
        Expr::and(named(1..=limit), either_participation()),
        named(1..=3),
        Expr::and(named([1]), Expr::val(ChannelLiteral::IsParticipant(true))),
        // The most participation states a page may carry.
        Expr::and(
            named(1..=limit),
            Expr::and(
                Expr::val(ChannelLiteral::IsParticipant(true)),
                Expr::val(ChannelLiteral::IsParticipant(true)),
            ),
        ),
    ];
    let refused = [
        // A membership check per candidate for each participation state.
        Expr::and(
            named(1..=3),
            Expr::and(either_participation(), either_participation()),
        ),
        Expr::and(
            named(1..=limit),
            Expr::and(
                Expr::val(ChannelLiteral::IsParticipant(true)),
                either_participation(),
            ),
        ),
        // Every channel of the user's teams, bounded by no id.
        either_participation(),
        Expr::val(ChannelLiteral::IsParticipant(false)),
        Expr::and(named(1..=limit + 1), either_participation()),
        Expr::and(
            named(1..=3),
            Expr::val(ChannelLiteral::NotificationState(
                item_filters::NotificationState::Unseen,
            )),
        ),
        Expr::val(ChannelLiteral::NotificationState(
            item_filters::NotificationState::Unseen,
        )),
        Expr::and(named(1..=3), Expr::val(ChannelLiteral::Importance(true))),
        Expr::or(named([1]), Expr::val(ChannelLiteral::TeamId(id(9)))),
        // Either a named channel or any channel the user has not joined.
        Expr::or(named([1]), Expr::val(ChannelLiteral::IsParticipant(false))),
        Expr::is_not(named([1])),
        Expr::and(Expr::is_not(named([1])), either_participation()),
        // NOT keeps every participation state it holds.
        Expr::and(
            named(1..=3),
            Expr::is_not(Expr::and(either_participation(), either_participation())),
        ),
        Expr::val(ChannelLiteral::TeamId(id(9))),
    ];
    for follow_up in [false, true] {
        for channels in admitted.clone() {
            assert!(
                directory_page_with_channels(channels.clone(), follow_up)
                    .is_channel_directory_page(),
                "{channels:?} (follow_up={follow_up})"
            );
        }
        for channels in refused.clone() {
            assert!(
                !directory_page_with_channels(channels.clone(), follow_up)
                    .is_channel_directory_page(),
                "{channels:?} (follow_up={follow_up})"
            );
        }
    }
}

/// A document filter that names `record`, negated when `negated`.
fn documents_naming(record: CrmAssociation, negated: bool) -> LiteralTree<DocumentLiteral> {
    let literal = Expr::val(DocumentLiteral::CrmAssociated(record));
    Some(Arc::new(if negated {
        Expr::is_not(literal)
    } else {
        literal
    }))
}

#[test]
fn channel_directory_pages_carry_no_scope_soup_turns_into_channel_ids() {
    let scopes: [(&str, fn(&mut EntityFilterAst)); 7] = [
        ("favorites", |filter| filter.favorites_only = Some(true)),
        // A record the document filter names is resolved the same way, even
        // under NOT.
        ("document company", |filter| {
            filter.document_filter = documents_naming(CrmAssociation::Company(id(7)), false);
        }),
        ("document contact", |filter| {
            filter.document_filter = documents_naming(CrmAssociation::Contact(id(7)), false);
        }),
        ("document company under NOT", |filter| {
            filter.document_filter = documents_naming(CrmAssociation::Company(id(7)), true);
        }),
        ("company", |filter| {
            filter.crm_association = Some(CrmAssociation::Company(id(7)));
        }),
        ("contact", |filter| {
            filter.crm_association = Some(CrmAssociation::Contact(id(7)));
        }),
        ("activity", |filter| {
            filter.crm_association = Some(CrmAssociation::Activity);
        }),
    ];
    for follow_up in [false, true] {
        for channels in [None, Some(Expr::and(named(1..=3), either_participation()))] {
            let page = || match channels.clone() {
                Some(channels) => directory_page_with_channels(channels, follow_up),
                None => request(
                    filter_for(Leg::ChannelThread, &Expr::val(Uuid::nil())),
                    follow_up,
                ),
            };
            assert!(page().is_channel_directory_page(), "follow_up={follow_up}");
            let mut unscoped = page();
            unscoped.cursor = unscoped.cursor.map(|mut filter| {
                filter.favorites_only = Some(false);
                filter
            });
            assert!(
                unscoped.is_channel_directory_page(),
                "favorites_only false (follow_up={follow_up})"
            );
            for (name, scope) in scopes {
                let mut scoped = page();
                scoped.cursor = scoped.cursor.map(|mut filter| {
                    scope(&mut filter);
                    filter
                });
                assert!(
                    !scoped.is_channel_directory_page(),
                    "{name} (follow_up={follow_up})"
                );
            }
        }
    }
}

#[test]
fn crm_company_search_reaches_the_listing_request() {
    let filter = |tree: Expr<CrmCompanyLiteral>| EntityFilterAst {
        crm_company_filter: Some(Arc::new(tree)),
        ..EntityFilterAst::default()
    };
    let search = |text: &str| Expr::val(CrmCompanyLiteral::Search(text.to_owned()));
    let build = |tree: Expr<CrmCompanyLiteral>, follow_up: bool| {
        request(Some(filter(tree)), follow_up).build_crm_company_request(&Some(team_receipt()))
    };
    for follow_up in [false, true] {
        let built = build(search("acme"), follow_up).expect("a company leg");
        assert_eq!(built.search.as_deref(), Some("acme"));
        assert!(built.company_ids.is_empty());

        let built = build(
            Expr::and(
                Expr::and(search("acme"), Expr::val(CrmCompanyLiteral::Hidden(true))),
                Expr::val(CrmCompanyLiteral::Id(id(5))),
            ),
            follow_up,
        )
        .expect("a company leg");
        assert_eq!(built.search.as_deref(), Some("acme"));
        assert_eq!(built.hidden, CrmCompanyHiddenFilter::HiddenOnly);
        assert_eq!(built.company_ids, [id(5)]);

        // One listing takes one text, and an `Or` over a search is no id list.
        for tree in [
            Expr::and(search("acme"), search("bolt")),
            Expr::or(search("acme"), Expr::val(CrmCompanyLiteral::Id(id(5)))),
        ] {
            assert!(build(tree, follow_up).is_none(), "follow_up={follow_up}");
        }
    }
}

#[test]
fn exact_company_id_lookups_include_hidden_while_lists_and_search_stay_visible_only() {
    let build = |ast: Option<EntityFilterAst>, follow_up: bool| {
        request(ast, follow_up)
            .build_crm_company_request(&Some(team_receipt()))
            .expect("a company leg")
    };
    let build_name =
        |ast: Option<EntityFilterAst>, direction: SoupSortDirection, follow_up: bool| {
            let sort = DynamicSort::name(direction);
            let cursor = if follow_up {
                SoupQuery::Property(Query::Cursor(CursorWithValAndFilter {
                    id: id(2),
                    limit: 50,
                    val: CursorVal {
                        sort_type: sort,
                        last_val: sort.position(
                            None,
                            Some("acme"),
                            chrono::DateTime::from_timestamp(1_700_000_000, 0).unwrap(),
                        ),
                    },
                    filter: ast,
                }))
            } else {
                SoupQuery::Property(Query::Sort(sort, ast))
            };
            SoupRequest {
                cursor,
                ..request(None, false)
            }
            .build_crm_company_request(&Some(team_receipt()))
            .expect("name-sorted company leg")
        };
    let with_company = |tree: Expr<CrmCompanyLiteral>| EntityFilterAst {
        crm_company_filter: Some(Arc::new(tree)),
        ..EntityFilterAst::default()
    };

    // Single-company and batched exact-ID reads resolve archived rows for
    // authorized callers across first pages, cursor continuations, and Name
    // sorts (matching `contact_ids_only`).
    for tree in [
        Expr::val(CrmCompanyLiteral::Id(id(10))),
        Expr::or(
            Expr::val(CrmCompanyLiteral::Id(id(10))),
            Expr::val(CrmCompanyLiteral::Id(id(11))),
        ),
    ] {
        for follow_up in [false, true] {
            let built = build(Some(with_company(tree.clone())), follow_up);
            assert_eq!(
                built.hidden,
                CrmCompanyHiddenFilter::IncludeHidden,
                "simple exact-id follow_up={follow_up}"
            );
            for direction in [SoupSortDirection::Asc, SoupSortDirection::Desc] {
                let built_name = build_name(Some(with_company(tree.clone())), direction, follow_up);
                assert_eq!(
                    built_name.hidden,
                    CrmCompanyHiddenFilter::IncludeHidden,
                    "name exact-id direction={direction:?} follow_up={follow_up}"
                );
            }
        }
    }

    // Browse lists, saved lists (explicit hidden=false), searches, favorites,
    // associations, and property filters stay visible-only across timestamp
    // and Name sorts, on both initial pages and cursor continuations.
    let single = Expr::val(CrmCompanyLiteral::Id(id(10)));
    for ast in [
        None,
        Some(EntityFilterAst::default()),
        Some(with_company(Expr::val(CrmCompanyLiteral::Hidden(false)))),
        Some(with_company(Expr::and(
            Expr::or(
                Expr::val(CrmCompanyLiteral::Id(id(10))),
                Expr::val(CrmCompanyLiteral::Id(id(11))),
            ),
            Expr::val(CrmCompanyLiteral::Hidden(false)),
        ))),
        Some(with_company(Expr::val(CrmCompanyLiteral::Search(
            "acme".to_owned(),
        )))),
        Some(with_company(Expr::and(
            single.clone(),
            Expr::val(CrmCompanyLiteral::Search("acme".to_owned())),
        ))),
        Some(EntityFilterAst {
            crm_company_filter: Some(Arc::new(single.clone())),
            favorites_only: Some(true),
            ..EntityFilterAst::default()
        }),
        Some(EntityFilterAst {
            crm_company_filter: Some(Arc::new(single.clone())),
            crm_association: Some(CrmAssociation::Company(id(10))),
            ..EntityFilterAst::default()
        }),
        Some(EntityFilterAst {
            crm_company_filter: Some(Arc::new(single.clone())),
            properties_filter: Some(Arc::new(Expr::is_not(Expr::val(PropertiesLiteral {
                property_definition_id: id(99),
                entity_type: None,
                value: item_filters::ast::properties::PropertyMatchValue::SelectOption(id(100)),
            })))),
            ..EntityFilterAst::default()
        }),
    ] {
        for follow_up in [false, true] {
            let built = build(ast.clone(), follow_up);
            assert_eq!(
                built.hidden,
                CrmCompanyHiddenFilter::VisibleOnly,
                "simple list/search stayed visible-only: follow_up={follow_up} {ast:?}"
            );
            let built_name = build_name(ast.clone(), SoupSortDirection::Asc, follow_up);
            assert_eq!(
                built_name.hidden,
                CrmCompanyHiddenFilter::VisibleOnly,
                "name list/search stayed visible-only: follow_up={follow_up} {ast:?}"
            );
        }
    }

    // Oversized exact-id batches (> MAX_EXACT_ID_INCLUDE_HIDDEN) stay visible-only
    // so the >500 SQL branch keeps the `crm_companies_team_hidden_id_idx` path.
    fn balanced_or(ids: &[Uuid]) -> Expr<CrmCompanyLiteral> {
        match ids {
            [only] => Expr::val(CrmCompanyLiteral::Id(*only)),
            many => {
                let (left, right) = many.split_at(many.len() / 2);
                Expr::or(balanced_or(left), balanced_or(right))
            }
        }
    }
    let oversized: Vec<Uuid> = (1..=crm_core::companies_repo::MAX_EXACT_ID_INCLUDE_HIDDEN + 1)
        .map(|n| id(n as u128))
        .collect();
    for follow_up in [false, true] {
        let built_oversized = build(Some(with_company(balanced_or(&oversized))), follow_up);
        assert_eq!(built_oversized.hidden, CrmCompanyHiddenFilter::VisibleOnly);
        let built_oversized_name = build_name(
            Some(with_company(balanced_or(&oversized))),
            SoupSortDirection::Asc,
            follow_up,
        );
        assert_eq!(
            built_oversized_name.hidden,
            CrmCompanyHiddenFilter::VisibleOnly
        );
    }

    // Explicit hidden=true requests archived companies only.
    for follow_up in [false, true] {
        let archived = build(
            Some(with_company(Expr::val(CrmCompanyLiteral::Hidden(true)))),
            follow_up,
        );
        assert_eq!(archived.hidden, CrmCompanyHiddenFilter::HiddenOnly);
        let archived_name = build_name(
            Some(with_company(Expr::val(CrmCompanyLiteral::Hidden(true)))),
            SoupSortDirection::Asc,
            follow_up,
        );
        assert_eq!(archived_name.hidden, CrmCompanyHiddenFilter::HiddenOnly);
    }
}
