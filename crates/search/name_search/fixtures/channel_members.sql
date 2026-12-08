-- The viewer shares a named channel with Ana and Bo, a DM with Ana and an
-- unnamed group with Bo. Ana is also in a channel the viewer left and in one
-- the viewer was never in.
INSERT INTO macro_user (id, username, email, stripe_customer_id)
VALUES
    ('d0000000-0000-0000-0000-000000000000', 'viewer', 'viewer@example.com', 'cus_viewer'),
    ('d0000000-0000-0000-0000-000000000001', 'ana', 'ana@example.com', 'cus_ana'),
    ('d0000000-0000-0000-0000-000000000002', 'bo', 'bo@example.com', 'cus_bo'),
    ('d0000000-0000-0000-0000-000000000003', 'outsider', 'outsider@example.com', 'cus_outsider');

INSERT INTO "User" (id, email, macro_user_id)
VALUES
    ('macro|viewer@example.com', 'viewer@example.com', 'd0000000-0000-0000-0000-000000000000'),
    ('macro|ana@example.com', 'ana@example.com', 'd0000000-0000-0000-0000-000000000001'),
    ('macro|bo@example.com', 'bo@example.com', 'd0000000-0000-0000-0000-000000000002'),
    ('macro|outsider@example.com', 'outsider@example.com', 'd0000000-0000-0000-0000-000000000003');

INSERT INTO macro_user_info (macro_user_id, first_name, last_name)
VALUES
    ('d0000000-0000-0000-0000-000000000000', 'Vera', 'Viewer'),
    ('d0000000-0000-0000-0000-000000000001', 'Ana', 'Lima'),
    ('d0000000-0000-0000-0000-000000000002', 'Bo', 'Chen'),
    ('d0000000-0000-0000-0000-000000000003', 'Oscar', 'Outsider');

INSERT INTO comms_channels (id, name, channel_type, owner_id, created_at, updated_at)
VALUES
    ('d1000000-0000-0000-0000-000000000001', 'Launch', 'public', 'macro|viewer@example.com', '2024-01-01 10:00:00+00', '2024-12-01 10:00:00+00'),
    ('d1000000-0000-0000-0000-000000000002', NULL, 'direct_message', 'macro|viewer@example.com', '2024-01-01 10:00:00+00', '2024-12-02 10:00:00+00'),
    ('d1000000-0000-0000-0000-000000000003', NULL, 'private', 'macro|viewer@example.com', '2024-01-01 10:00:00+00', '2024-12-03 10:00:00+00'),
    ('d1000000-0000-0000-0000-000000000004', 'Secret Plans', 'private', 'macro|ana@example.com', '2024-01-01 10:00:00+00', '2024-12-04 10:00:00+00'),
    ('d1000000-0000-0000-0000-000000000005', 'Old Team', 'private', 'macro|ana@example.com', '2024-01-01 10:00:00+00', '2024-12-05 10:00:00+00');

INSERT INTO comms_channel_participants (channel_id, role, user_id, left_at)
VALUES
    ('d1000000-0000-0000-0000-000000000001', 'owner', 'macro|viewer@example.com', NULL),
    ('d1000000-0000-0000-0000-000000000001', 'member', 'macro|ana@example.com', NULL),
    ('d1000000-0000-0000-0000-000000000001', 'member', 'macro|bo@example.com', NULL),
    ('d1000000-0000-0000-0000-000000000002', 'owner', 'macro|viewer@example.com', NULL),
    ('d1000000-0000-0000-0000-000000000002', 'member', 'macro|ana@example.com', NULL),
    ('d1000000-0000-0000-0000-000000000003', 'owner', 'macro|viewer@example.com', NULL),
    ('d1000000-0000-0000-0000-000000000003', 'member', 'macro|bo@example.com', NULL),
    ('d1000000-0000-0000-0000-000000000004', 'owner', 'macro|ana@example.com', NULL),
    ('d1000000-0000-0000-0000-000000000004', 'member', 'macro|outsider@example.com', NULL),
    ('d1000000-0000-0000-0000-000000000005', 'owner', 'macro|ana@example.com', NULL),
    ('d1000000-0000-0000-0000-000000000005', 'member', 'macro|viewer@example.com', '2024-06-01 10:00:00+00');
