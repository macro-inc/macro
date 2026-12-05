//! Requests of a code-mode run whose program passed the agent permissions
//! gate, and the SDK handle each such request names.

use ::axum::extract::Request;

use super::MacroAuthorizationState;
use crate::MacroAuthorizationService;

#[cfg(test)]
mod test;

/// Set by the code-mode runtime (`code_execution`'s `bootstrap.mjs`) on a
/// permission-gated run's SDK request made through a handle: the handle's
/// SDK class and id, as `<Class>;id=<id>` (`Task;id=0b5…`). Only the gated
/// run's signed claim ([`request_is_permission_gated`]) says whether to act
/// on it: an analyzed program can't set headers, and an ungated request may
/// say anything.
pub const SDK_RECEIVER_HEADER: &str = "x-macro-sdk-receiver";

/// The SDK handle a request names in [`SDK_RECEIVER_HEADER`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SdkReceiver {
    /// The handle's SDK class, such as `Task` or `Document`.
    pub class: String,
    /// The id the handle was made with.
    pub id: String,
}

impl SdkReceiver {
    /// Read `<Class>;id=<id>`: a class name of letters and digits, and an id
    /// of letters, digits, `-` and `_`. Anything else is no handle.
    pub fn parse(value: &str) -> Option<Self> {
        use nom::Parser as _;
        use nom::bytes::complete::{tag, take_while1};
        use nom::combinator::{all_consuming, verify};
        let class = verify(
            take_while1::<_, &str, ()>(|c: char| c.is_ascii_alphanumeric()),
            |class: &str| class.len() <= 64 && class.starts_with(|c: char| c.is_ascii_uppercase()),
        );
        let id = verify(
            take_while1(|c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
            |id: &str| id.len() <= 128,
        );
        let (_, (class, _, id)) = all_consuming((class, tag(";id="), id))
            .parse(value)
            .ok()?;
        Some(Self {
            class: class.to_owned(),
            id: id.to_owned(),
        })
    }

    /// The handle `request` names, if any.
    pub fn of(request: &Request) -> Option<Self> {
        request
            .headers()
            .get(SDK_RECEIVER_HEADER)?
            .to_str()
            .ok()
            .and_then(Self::parse)
    }
}

/// Whether `request`'s credential is a valid Macro API JWT signed
/// `permission_gated`, read through the cached
/// [`macro_auth::credential::request_credential`] the route's own
/// authentication uses. Never a header: a request without the signed claim
/// is not gated, whatever it says.
pub async fn request_is_permission_gated<Svc: MacroAuthorizationService>(
    request: Request,
    authorization: &MacroAuthorizationState<Svc>,
) -> (Request, bool) {
    let (mut parts, body) = request.into_parts();
    let token = match macro_auth::credential::request_credential(&mut parts) {
        Ok(macro_auth::credential::RequestCredential {
            kind: macro_auth::credential::CredentialKind::UserToken { token, .. },
            ..
        }) => Some(token),
        _ => None,
    };
    let gated = match token {
        Some(token) => authorization.service.is_permission_gated(&token).await,
        None => false,
    };
    (Request::from_parts(parts, body), gated)
}
