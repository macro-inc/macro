use std::collections::{BTreeSet, HashSet};

use crate::{
    models::{
        EMAIL_RECIPIENT_SCORE_TOTAL_MESSAGE_BUDGET, EmailErr, EmailRecipientScore, LinkLabel,
        MAX_EMAIL_RECIPIENT_SCORE_INBOXES, MAX_EMAIL_RECIPIENT_SCORE_LIMIT, UserEmailLink,
    },
    ports::{EmailUserRepo, EmailUserService},
};
use macro_user_id::{email::ReadEmailParts, user_id::MacroUserIdStr};
use subsequence_match::ranking::is_automated_recipient;

use super::EmailServiceImpl;

#[cfg(test)]
mod test;

impl<T, U, E, CS, Eam, B> EmailUserService for EmailServiceImpl<T, U, E, CS, Eam, B>
where
    T: EmailUserRepo,
    U: Send + Sync + 'static,
    E: Send + Sync + 'static,
    CS: Send + Sync + 'static,
    Eam: Send + Sync + 'static,
    B: Send + Sync + 'static,
{
    async fn get_user_email_senders(
        &self,
        macro_id: MacroUserIdStr<'static>,
        link_id: uuid::Uuid,
    ) -> Result<Vec<crate::senders::SendAsAddress>, EmailErr> {
        let inboxes = self.email_repo.user_accessible_inboxes(macro_id).await?;
        let link = inboxes
            .iter()
            .find(|link| link.id == link_id)
            .ok_or(EmailErr::InboxNotFound)?;
        if link.provider.uses_mailbox_framework() {
            return Ok(vec![crate::senders::SendAsAddress {
                email_address: link.email_address.clone(),
                display_name: None,
                verified: true,
            }]);
        }
        self.sender_provider
            .send_as(link, false)
            .await
            .map(super::senders::verified_senders)
    }

    async fn get_user_email_labels(
        &self,
        macro_id: MacroUserIdStr<'static>,
    ) -> Result<Vec<LinkLabel>, EmailErr> {
        let inboxes = self.email_repo.user_accessible_inboxes(macro_id).await?;
        let mut labels = Vec::new();

        // Preserve the REST analog's stable inbox order and each inbox's
        // repository-defined label order while aggregating owned and delegated
        // inboxes in the domain service.
        for inbox in inboxes {
            labels.extend(self.email_repo.user_labels_for_link(inbox.id).await?);
        }

        Ok(labels)
    }

    async fn get_user_email_links(
        &self,
        macro_id: MacroUserIdStr<'static>,
    ) -> Result<Vec<UserEmailLink>, EmailErr> {
        let details = self.email_repo.user_inbox_details(macro_id).await?;
        let mut links = Vec::with_capacity(details.len());
        for details in details {
            let filters = self.email_repo.user_sender_filters(details.id).await?;
            let draft_is_signal =
                draft_sender_is_signal(details.email_address.0.as_ref(), &filters);
            links.push(UserEmailLink::from_details(details, draft_is_signal));
        }
        Ok(links)
    }

    async fn get_user_email_recipient_scores(
        &self,
        macro_id: MacroUserIdStr<'static>,
        limit: usize,
    ) -> Result<Vec<EmailRecipientScore>, EmailErr> {
        let limit = limit.clamp(1, MAX_EMAIL_RECIPIENT_SCORE_LIMIT);
        let mut inboxes = self
            .email_repo
            .user_usable_inboxes(macro_id.clone())
            .await?;
        if inboxes.is_empty() {
            return Ok(Vec::new());
        }

        // Keep the viewer's own primary inbox first, followed by other owned
        // inboxes and then delegated inboxes, so newer delegated primary links
        // can never push the viewer's own inbox past the 20-inbox cap.
        inboxes.sort_by(|left, right| {
            let left_own_primary = left.is_primary && left.macro_id == macro_id;
            let right_own_primary = right.is_primary && right.macro_id == macro_id;
            let left_own = left.macro_id == macro_id;
            let right_own = right.macro_id == macro_id;
            right_own_primary
                .cmp(&left_own_primary)
                .then_with(|| right_own.cmp(&left_own))
                .then_with(|| right.is_primary.cmp(&left.is_primary))
                .then_with(|| right.created_at.cmp(&left.created_at))
                .then_with(|| left.id.cmp(&right.id))
        });

        let mut excluded = BTreeSet::new();
        excluded.insert(macro_id.email_str().to_ascii_lowercase());
        let mut seen_links = HashSet::new();
        let mut link_ids = Vec::with_capacity(inboxes.len().min(MAX_EMAIL_RECIPIENT_SCORE_INBOXES));
        for inbox in inboxes {
            excluded.insert(inbox.email_address.0.as_ref().to_ascii_lowercase());
            if seen_links.insert(inbox.id) && link_ids.len() < MAX_EMAIL_RECIPIENT_SCORE_INBOXES {
                link_ids.push(inbox.id);
            }
        }
        let excluded_emails: Vec<String> = excluded.into_iter().collect();

        // Automated addresses (noreply, notifications, etc.) are filtered after
        // the query so the database stays free of local-part regex rules;
        // over-fetch slightly to still fill `limit`. Divide the total message
        // budget across accessible inboxes so total DB work stays bounded even
        // when a viewer has many connected or delegated inboxes.
        let per_link_message_limit =
            (EMAIL_RECIPIENT_SCORE_TOTAL_MESSAGE_BUDGET / link_ids.len()).max(1);
        let sql_limit = limit.saturating_add(100).min(1_000);
        let raw_scores = self
            .email_repo
            .user_email_recipient_scores_for_links(
                &link_ids,
                &excluded_emails,
                per_link_message_limit,
                sql_limit,
            )
            .await?;

        let mut seen_users = HashSet::with_capacity(raw_scores.len().min(limit));
        let mut scores = Vec::with_capacity(raw_scores.len().min(limit));
        for row in raw_scores {
            let Ok(user_id) = MacroUserIdStr::try_from_email(&row.email) else {
                continue;
            };
            let email = user_id.email_part();
            if is_automated_recipient(email.local_part(), email.domain_part()) {
                continue;
            }
            if !seen_users.insert(user_id.clone()) {
                continue;
            }
            scores.push(EmailRecipientScore {
                user_id,
                frecency_ms: row.frecency_ms.max(1),
                last_sent_ms: row.last_sent_ms.max(1),
            });
            if scores.len() == limit {
                break;
            }
        }
        Ok(scores)
    }
}

/// Mirror the sender override precedence used by thread importance: an exact
/// address rule wins over a domain rule, and unclassified drafts are Signal.
fn draft_sender_is_signal(address: &str, filters: &[crate::models::EmailFilter]) -> bool {
    let domain = address
        .rsplit_once('@')
        .map(|(_, domain)| domain)
        .unwrap_or("");
    let by_address = |filter: &crate::models::EmailFilter| {
        filter
            .email_address
            .as_deref()
            .is_some_and(|value| value.eq_ignore_ascii_case(address))
    };
    let by_domain = |filter: &crate::models::EmailFilter| {
        filter
            .email_domain
            .as_deref()
            .is_some_and(|value| value.eq_ignore_ascii_case(domain))
    };
    if filters.iter().any(by_address) {
        return filters
            .iter()
            .filter(|filter| by_address(filter))
            .any(|filter| filter.is_important);
    }
    !filters.iter().any(by_domain)
        || filters
            .iter()
            .filter(|filter| by_domain(filter))
            .any(|filter| filter.is_important)
}
