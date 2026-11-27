//! What earlier builds stored, read into today's model. A board stored
//! before boards named a card title has none; a lane stored before people
//! grouped boards names its option, or `null` for the lane of empty cells,
//! as `option`; and a card move the journal kept from then names its lane
//! the same way. The model stays strict: the leniency lives here, where
//! stored rows are read.

include!("stored_body.rs");

#[cfg(test)]
mod test;
