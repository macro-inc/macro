//! Whether a model is told about generative UI's widgets, per person: the
//! port hosts answer from `enable-generative-ui`
//! ([`dynamic_ui::GENERATIVE_UI_FLAG`]).

use dynamic_ui::Offer;
use macro_user_id::user_id::MacroUserIdStr;
use std::future::Future;
use std::pin::Pin;

/// Which widgets a model working for a person is told about.
pub trait GenerativeUiPolicy: Send + Sync {
    /// The offer for `user`, the person the model works for (a chat's or a
    /// session's owner); an unreadable flag offers today's widgets.
    fn offer<'a>(
        &'a self,
        user: &'a MacroUserIdStr<'_>,
    ) -> Pin<Box<dyn Future<Output = Offer> + Send + 'a>>;
}

/// Today's widgets for everyone: a deployment with no flag provider.
pub struct NoGenerativeUi;

impl GenerativeUiPolicy for NoGenerativeUi {
    fn offer<'a>(
        &'a self,
        _: &'a MacroUserIdStr<'_>,
    ) -> Pin<Box<dyn Future<Output = Offer> + Send + 'a>> {
        Box::pin(async { Offer::Views })
    }
}
