//! Translate Soup pagination into the CRM contact listing contract.

use crm_core::{
    auth::CrmTeamReceipt,
    contact_listing::{CrmContactListQuery, CrmContactListing},
};
use entity_access_core::models::{EntityAccessReceipt, MemberTeamRole};
use item_filters::ast::EntityFilterAst;
use macro_user_id::user_id::MacroUserIdStr;

use super::{SoupErr, SoupRequest, SoupSortDirection};

pub(crate) struct GetCrmContactsRequest {
    pub user_id: MacroUserIdStr<'static>,
    pub access: Option<CrmTeamReceipt<MemberTeamRole>>,
    pub query: CrmContactListQuery,
}

impl SoupRequest<Option<EntityFilterAst>> {
    pub(crate) fn build_crm_contact_request(
        &self,
        team_receipt: Option<&EntityAccessReceipt<MemberTeamRole>>,
        listing: CrmContactListing,
    ) -> Result<Option<GetCrmContactsRequest>, SoupErr> {
        if self.properties_filter_blocks_propertyless() {
            return Ok(None);
        }
        let Some(filter) = self
            .entity_ast()
            .and_then(|ast| ast.crm_contact_filter.as_deref())
        else {
            return Ok(None);
        };
        let Some((sort, cursor)) = self.crm_list_order() else {
            return Ok(None);
        };
        let access = team_receipt
            .cloned()
            .map(CrmTeamReceipt::from_team_receipt)
            .transpose()
            .map_err(|_| SoupErr::CrmErr)?;
        Ok(Some(GetCrmContactsRequest {
            user_id: self.user.clone(),
            access,
            query: CrmContactListQuery {
                filter: filter.clone(),
                sort,
                cursor,
                ascending: matches!(self.sort_direction, SoupSortDirection::Asc),
                limit: self.limit.clamp(1, listing.max_limit()),
                listing,
            },
        }))
    }
}
