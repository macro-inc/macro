-- One owner, three teams, and a task for each binding shape, all on system
-- Status options. Team 1 binds three tasks; teams 2 and 3 one each.
INSERT INTO macro_user (id, username, email, stripe_customer_id)
VALUES ('00000000-0000-0000-0000-0000000000aa', 'owner@example.com', 'owner@example.com', 'cus_placeholder');
INSERT INTO "User" (id, email, macro_user_id)
VALUES ('macro|owner@example.com', 'owner@example.com', '00000000-0000-0000-0000-0000000000aa');

INSERT INTO "Document" (id, name, owner)
SELECT id, 'Test task', 'macro|owner@example.com' FROM (VALUES
    ('10000000-0000-0000-0000-000000000001'), ('10000000-0000-0000-0000-000000000002'),
    ('10000000-0000-0000-0000-000000000003'), ('10000000-0000-0000-0000-000000000004'),
    ('10000000-0000-0000-0000-000000000005'), ('10000000-0000-0000-0000-000000000006'),
    ('10000000-0000-0000-0000-000000000007')
) task(id);

INSERT INTO task_catalog_bindings (document_id, scope_kind, user_id, team_id) VALUES
    ('10000000-0000-0000-0000-000000000001', 'personal', 'macro|owner@example.com', NULL),
    ('10000000-0000-0000-0000-000000000002', 'team', NULL, '20000000-0000-0000-0000-000000000001'),
    ('10000000-0000-0000-0000-000000000003', 'system', NULL, NULL),
    ('10000000-0000-0000-0000-000000000004', 'team', NULL, '20000000-0000-0000-0000-000000000001'),
    ('10000000-0000-0000-0000-000000000005', 'team', NULL, '20000000-0000-0000-0000-000000000002'),
    ('10000000-0000-0000-0000-000000000006', 'team', NULL, '20000000-0000-0000-0000-000000000003'),
    ('10000000-0000-0000-0000-000000000007', 'team', NULL, '20000000-0000-0000-0000-000000000001');

-- Personal: In Progress. Team 1: Completed, Canceled and unset. System-bound: Not Started.
INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values, status_option_group) VALUES
    ('30000000-0000-0000-0000-000000000001', '10000000-0000-0000-0000-000000000001', 'TASK',
        '00000001-0000-0000-0000-000000000002', '{"type": "SelectOption", "value": ["00000001-0000-0000-0002-000000000002"]}', 'started'),
    ('30000000-0000-0000-0000-000000000002', '10000000-0000-0000-0000-000000000002', 'TASK',
        '00000001-0000-0000-0000-000000000002', '{"type": "SelectOption", "value": ["00000001-0000-0000-0002-000000000004"]}', 'completed'),
    ('30000000-0000-0000-0000-000000000003', '10000000-0000-0000-0000-000000000003', 'TASK',
        '00000001-0000-0000-0000-000000000002', '{"type": "SelectOption", "value": ["00000001-0000-0000-0002-000000000001"]}', 'unstarted'),
    ('30000000-0000-0000-0000-000000000004', '10000000-0000-0000-0000-000000000004', 'TASK',
        '00000001-0000-0000-0000-000000000002', NULL, NULL),
    ('30000000-0000-0000-0000-000000000007', '10000000-0000-0000-0000-000000000007', 'TASK',
        '00000001-0000-0000-0000-000000000002', '{"type": "SelectOption", "value": ["00000001-0000-0000-0002-000000000005"]}', 'canceled');
