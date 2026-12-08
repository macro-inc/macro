//! How a contact read from a message is stored.

use email_types::db::contact::ContactPhotoless;

/// Lowercases the address and cleans the name with
/// [`email_utils::normalize_contact_name`]: no name for automated senders or
/// for a name holding an address, service suffixes stripped.
pub fn normalize_contact(contact: ContactPhotoless) -> ContactPhotoless {
    let normalized_name =
        email_utils::normalize_contact_name(&contact.email_address, contact.name.as_deref());

    ContactPhotoless {
        id: contact.id,
        link_id: contact.link_id,
        email_address: contact.email_address.to_lowercase(),
        name: normalized_name,
    }
}
