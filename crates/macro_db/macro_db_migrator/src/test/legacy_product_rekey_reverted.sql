-- After the down migration: every pin, standing approval and routine is as
-- it was, and the record is gone.
DO $$
BEGIN
    ASSERT NOT EXISTS (
        (SELECT bot_id, app_slug, server_name, created_at FROM agent_mcp_servers
         EXCEPT SELECT bot_id, app_slug, server_name, created_at FROM rekey_pins_before)
        UNION ALL
        (SELECT bot_id, app_slug, server_name, created_at FROM rekey_pins_before
         EXCEPT SELECT bot_id, app_slug, server_name, created_at FROM agent_mcp_servers)),
        'the pins are back';
    ASSERT NOT EXISTS (
        (SELECT * FROM agent_session_tool_standing_approval
         EXCEPT SELECT * FROM rekey_approvals_before)
        UNION ALL
        (SELECT * FROM rekey_approvals_before
         EXCEPT SELECT * FROM agent_session_tool_standing_approval)),
        'the standing approvals are back';
    ASSERT NOT EXISTS (
        SELECT 1 FROM scheduled_action AS action
        JOIN rekey_routines_before AS before USING (id)
        WHERE action.task <> before.task),
        'the routines are back';
    ASSERT to_regclass('legacy_product_rekey') IS NULL, 'the record is dropped';
END $$;
