//! What a widget use case can fail with.

/// A widget use case's failure.
#[derive(Debug, thiserror::Error)]
pub enum HomeWidgetError {
    /// The person has no widget of that item.
    #[error("not on your Home")]
    NotFound,
    /// The person can't open the item.
    #[error("you can't open that item")]
    Forbidden,
    /// Home shows documents and databases only.
    #[error("Home shows documents and databases only")]
    UnsupportedItem,
    /// Only a person in Macro's app changes their Home: never a page, an
    /// agent, an internal caller or any other program.
    #[error("only you can change your Home")]
    PersonOnly,
    /// The person's Home shows as many widgets as it holds.
    #[error("Home shows at most {0} widgets; remove one first")]
    TooMany(usize),
    /// What was asked is not a widget's shape.
    #[error("{0}")]
    InvalidRequest(String),
    /// Anything else.
    #[error("internal home widget error: {0:?}")]
    Internal(rootcause::Report),
}

impl From<rootcause::Report> for HomeWidgetError {
    fn from(report: rootcause::Report) -> Self {
        Self::Internal(report)
    }
}
