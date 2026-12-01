-- When a host was confirmed to hold every guest image a release channel
-- targets or has as candidate. Purchases are placed only on hosts that have
-- it as well as `admitting`, so a host added later (by hand, with NULL)
-- takes none until the channel image pass has staged those images on it.
-- Hosts that exist already serve purchases, so they are marked now and
-- nothing changes for them; a host its control plane registers (the local
-- Docker host, which holds no image files) is marked as it is registered.

-- Purchases and effect leases lock host rows; never queue behind one of them.
SET LOCAL lock_timeout = '3s';

ALTER TABLE hosted_runtime_host ADD COLUMN images_staged_at TIMESTAMPTZ;

-- A handful of rows.
UPDATE hosted_runtime_host SET images_staged_at = registered_at;
