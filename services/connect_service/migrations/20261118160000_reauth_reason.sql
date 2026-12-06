-- Why Connect marked a connection needs_reauth, when it knows: `vendor_rejected`
-- (the vendor refused the grant, as on a refresh) or `replaced_by_new_consent`
-- (the vendor ended the grant when the same vendor account consented again
-- for another of the customer's users). Shown to the customer beside the
-- status; cleared when the connection is active again. NULL: unknown, or
-- marked before this column.
ALTER TABLE connections ADD COLUMN reauth_reason text;
