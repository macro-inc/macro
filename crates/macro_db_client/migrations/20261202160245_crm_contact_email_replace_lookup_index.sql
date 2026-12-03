-- no-transaction
-- The ordered (email, contact_id) index also serves email-only lookups.
-- Keeping the narrower index lets generic plans sort an unbounded match set.
DROP INDEX CONCURRENTLY IF EXISTS crm_contact_emails_email_idx;
