use super::*;
use crm_core::contact_listing::{CrmContactListing, MAX_CONTACT_SYNC_CHUNK};
use crm_core::service::MAX_CONTACT_SEARCH_LIMIT;
use item_filters::ast::crm_contact::CrmContactLiteral;

fn contacts(limit: u16) -> SoupRequest<Option<EntityFilterAst>> {
    let filter = EntityFilterAst {
        crm_contact_filter: Some(Arc::new(Expr::val(CrmContactLiteral::Include))),
        ..EntityFilterAst::default()
    };
    SoupRequest {
        soup_type: SoupType::Expanded,
        limit,
        cursor: SoupQuery::Simple(SimpleQueryInner(Query::Sort(
            SimpleSortMethod::CreatedAt,
            Some(filter),
        ))),
        sort_direction: SoupSortDirection::Desc,
        user: MacroUserIdStr::parse_from_str("macro|user@example.com").unwrap(),
        email_preview_view: PreviewView::default(),
        link_ids: Vec::new(),
    }
}

#[test]
fn only_a_sync_read_lists_more_contacts_than_a_page() {
    for (listing, bound) in [
        (CrmContactListing::Page, MAX_CONTACT_SEARCH_LIMIT),
        (CrmContactListing::SyncChunk, MAX_CONTACT_SYNC_CHUNK),
        (CrmContactListing::SyncMembership, MAX_CONTACT_SYNC_CHUNK),
    ] {
        let query = contacts(u16::MAX)
            .build_crm_contact_request(None, listing)
            .unwrap()
            .expect("a contact filter lists contacts")
            .query;
        assert_eq!((query.limit, query.listing), (bound, listing));
    }
    assert!(MAX_CONTACT_SEARCH_LIMIT < MAX_CONTACT_SYNC_CHUNK);
}
