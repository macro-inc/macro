//! Adapters for authentication service use cases.

pub mod agent_connections;
pub mod agent_mailboxes;
pub mod agent_picture_events;
pub mod crm_member_access;
pub mod email_code_signup;
pub mod email_code_signup_ceiling;
pub mod google_identity_links;
mod internal_cleanup;
pub mod invite_rewards;
pub mod microsoft;
pub mod paid_plan;
pub mod signup_recovery;
pub mod stripe_audit;
pub mod stripe_consumers;
pub mod stripe_identity;
pub mod subscription_checkout;
pub mod team_channels;
pub mod team_owned_entity_cleanup;
pub mod token_subjects;
pub mod user_deletion;

pub mod subscription_billing;
pub mod subscription_plan;
