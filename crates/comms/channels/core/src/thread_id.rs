//! The id of a message thread.

#[cfg(test)]
mod test;

id_newtype::uuid_id!(
    /// The id of a message thread: the id of the message its replies answer.
    #[cfg_attr(feature = "schema", schema(value_type = String, format = Uuid))]
    pub ThreadId;
    cfg_attr(feature = "schema", derive_unchecked(utoipa::ToSchema))
);
