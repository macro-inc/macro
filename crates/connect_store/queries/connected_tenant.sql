SELECT tenant, mcp_url AS "mcp_url?" FROM connection_tenants
WHERE customer_id = $1 AND external_user_id = $2 AND app_id = $3
