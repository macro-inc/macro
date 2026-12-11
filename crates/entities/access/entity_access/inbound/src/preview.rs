//! The batch preview routes' callers, mapped onto the preview policy.

use entity_access_core::preview::PreviewViewer;
use macro_authorization_inbound::UserOrInternalServiceAuthorization;

#[cfg(test)]
mod test;

/// The preview viewer for a caller a `UserOrInternalService` extractor admitted.
///
/// No credential is [`PreviewViewer::Anonymous`]; a user, or an internal
/// service acting for one, is that user; an internal service acting for no
/// user is [`PreviewViewer::Internal`].
pub fn preview_viewer(
    authorization: Option<&UserOrInternalServiceAuthorization>,
) -> PreviewViewer<'_> {
    match authorization.map(UserOrInternalServiceAuthorization::acting_user) {
        None => PreviewViewer::Anonymous,
        Some(Some(user)) => PreviewViewer::User(&user.macro_user_id),
        Some(None) => PreviewViewer::Internal,
    }
}
