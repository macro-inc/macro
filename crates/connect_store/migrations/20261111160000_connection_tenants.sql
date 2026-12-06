-- The vendor account a user connects, for apps whose address differs per
-- account (Zendesk's subdomain). Entered on the connect page; it picks the MCP
-- server, its authorization server, and the gateway's upstream.
CREATE TABLE connection_tenants (
    customer_id uuid NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    external_user_id text NOT NULL,
    app_id text NOT NULL,
    tenant text NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (customer_id, external_user_id, app_id)
);
