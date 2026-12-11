-- Before catalog_composio_serves_meta_ads: what serves, kept to compare.
CREATE TABLE meta_ads_serving_before AS
SELECT integration_id, source FROM integrations WHERE status IN ('healthy', 'degraded');

DO $$
BEGIN
    ASSERT NOT EXISTS (SELECT 1 FROM meta_ads_serving_before WHERE integration_id = 'meta_ads'),
           'Meta Ads already serves';
END $$;
