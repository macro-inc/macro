-- Macro Connect's Microsoft is no longer offered: its Entra app is not
-- publisher-verified yet, so most outside work users can't consent. The
-- `macro_connect` rows of the integration `microsoft` and of its products
-- (the rows `part_of` it: OneDrive, Excel, OneNote, SharePoint, Bookings,
-- Entra ID) that serve go `deprecating`. Nothing else serves them, so the
-- integration leaves the catalog; a user holding a connection sees it
-- unavailable and the connection keeps its state. No row is deleted, and no
-- other source's rows (Pipedream's `microsoft_*`) or the native Outlook mail
-- link (not in this catalog) change.
--
-- Recorded in integration_catalog_history; the down migration serves the
-- rows again if they are still as this left them. Writes the table, not the
-- view `integrations`. The table is small and only the catalog routes write it.

SET LOCAL lock_timeout = '5s';

WITH stopped AS (
    UPDATE integration_sources AS serving
    SET status = 'deprecating',
        status_since = now(),
        status_set_by = 'migration:catalog_macro_connect_microsoft_not_offered'
    FROM integration_sources AS prior
    WHERE prior.integration_id = serving.integration_id
      AND prior.source = serving.source
      AND serving.source = 'macro_connect'
      AND (serving.integration_id = 'microsoft' OR serving.part_of = 'microsoft')
      AND serving.status IN ('healthy', 'degraded')
    RETURNING serving.integration_id, serving.source, serving.status_set_by,
              to_jsonb(prior) AS before, to_jsonb(serving) AS after
)
INSERT INTO integration_catalog_history (set_by, reason, kind, integration_id, source, before, after)
SELECT status_set_by,
       'Microsoft not ready for end users: Entra publisher verification pending',
       'integration', integration_id, source, before, after
FROM stopped;
