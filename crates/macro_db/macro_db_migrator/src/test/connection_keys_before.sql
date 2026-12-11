-- Before connection_stores_keyed_by_integration: one user's connections in
-- every store, shaped like dev's and prod's rows, plus an integration put on
-- a source since the split, which has no integration_apps row yet.
INSERT INTO macro_user (id, username, email, stripe_customer_id)
VALUES ('019a0000-0000-7000-8000-0000000000aa', 'keys', 'keys@example.com', 'cus_keys');
INSERT INTO "User" (id, email, macro_user_id)
VALUES ('macro|keys@example.com', 'keys@example.com', '019a0000-0000-7000-8000-0000000000aa');

INSERT INTO integration_sources (integration_id, source, source_app, status, status_set_by)
VALUES ('put_since_split', 'nango', 'put-since-split', 'healthy', 'operator@test');

-- Connect: providers named by a catalog row (two whose integration id
-- differs from the provider id) and one no row names.
INSERT INTO connector_grants
    (grant_id, user_id, provider_id, refresh_token_ciphertext, kms_key_id, encryption_version)
VALUES
    ('grant-google', 'macro|keys@example.com', 'google', '\x00', 'key', 1),
    ('grant-notion', 'macro|keys@example.com', 'notion', '\x00', 'key', 1),
    ('grant-coda', 'macro|keys@example.com', 'coda-mcp', '\x00', 'key', 1),
    ('grant-gone', 'macro|keys@example.com', 'gone-provider', '\x00', 'key', 1);
INSERT INTO connector_connections (user_id, provider_id, server_name, grant_id)
VALUES
    ('macro|keys@example.com', 'google', 'Google', 'grant-google'),
    ('macro|keys@example.com', 'notion', 'Notion', 'grant-notion'),
    ('macro|keys@example.com', 'coda-mcp', 'Coda', 'grant-coda'),
    ('macro|keys@example.com', 'gone-provider', 'Gone', 'grant-gone');

-- Composio: an integration id, a toolkit slug older code stored (prod holds
-- `metaads`), and a product.
INSERT INTO composio_connections (user_id, app_slug, server_name, auth_config_id, connected_account_id)
VALUES
    ('macro|keys@example.com', 'slack', 'Slack', 'ac_1', 'ca_1'),
    ('macro|keys@example.com', 'metaads', 'Meta Ads', 'ac_2', 'ca_2'),
    ('macro|keys@example.com', 'google_drive', 'Google Drive', 'ac_3', 'ca_3');

INSERT INTO nango_connections (user_id, app_slug, server_name, integration_key, connection_id)
VALUES
    ('macro|keys@example.com', 'slack', 'Slack', 'slack', 'conn_1'),
    ('macro|keys@example.com', 'put_since_split', 'Put', 'put-since-split', 'conn_2');

-- Pipedream: a slug a Pipedream row maps (`slack_v2` is Slack), a slug that
-- is the integration id with no Pipedream row, a product, and an original
-- Macro Connect row.
INSERT INTO pipedream_mcp_connections (user_id, app_slug, server_name, account_id, provider)
VALUES
    ('macro|keys@example.com', 'slack_v2', 'Slack', 'apn_1', 'pipedream'),
    ('macro|keys@example.com', 'linear', 'Linear', 'apn_2', 'pipedream'),
    ('macro|keys@example.com', 'google_drive', 'Google Drive', 'apn_3', 'pipedream'),
    ('macro|keys@example.com', 'meta_ads', 'Meta Ads', 'app_4', 'connect');

INSERT INTO github_links (id, macro_id, fusionauth_user_id, github_username, github_user_id)
VALUES ('019a0000-0000-7000-8000-0000000000ab', 'macro|keys@example.com',
        '019a0000-0000-7000-8000-0000000000ac', 'octocat', '12345');
