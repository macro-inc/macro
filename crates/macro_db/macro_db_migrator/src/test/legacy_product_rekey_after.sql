-- After rekey_legacy_product_integration_ids: no product id is stored, each
-- integration is pinned, approved and required once, and every change is
-- recorded.
DO $$
BEGIN
    ASSERT (SELECT array_agg(bot_id::text || ' ' || app_slug || ' ' || server_name
                             ORDER BY bot_id, app_slug)
            FROM agent_mcp_servers) = ARRAY[
        '00000000-0000-7000-9000-000000000001 google Google',
        '00000000-0000-7000-9000-000000000001 linear Linear',
        '00000000-0000-7000-9000-000000000002 google Google',
        '00000000-0000-7000-9000-000000000003 microsoft Microsoft'],
        'agents pin each integration once, and no product';
    ASSERT (SELECT created_at FROM agent_mcp_servers
            WHERE bot_id = '00000000-0000-7000-9000-000000000001' AND app_slug = 'google')
           = '2026-01-01'::timestamptz,
        'the integration pin takes the first product pin''s place';
    ASSERT (SELECT array_agg(server_slug ORDER BY server_slug)
            FROM agent_session_tool_standing_approval) = ARRAY['google', 'linear'],
        'standing approvals name each integration once';
    ASSERT (SELECT task -> 'mcp_servers' FROM scheduled_action
            WHERE id = '00000000-0000-7000-b000-000000000001')
           = '[{"app_slug": "google", "server_name": "Google"},
               {"app_slug": "linear", "server_name": "Linear"}]'::jsonb,
        'a routine requires each integration once, at its first place';
    ASSERT (SELECT task FROM scheduled_action WHERE id = '00000000-0000-7000-b000-000000000002')
           = (SELECT task FROM rekey_routines_before WHERE id = '00000000-0000-7000-b000-000000000002'),
        'a routine naming no product is untouched';
    ASSERT (SELECT count(*) FROM legacy_product_rekey) = 10,
        'every added, removed and rewritten row is recorded';
END $$;
