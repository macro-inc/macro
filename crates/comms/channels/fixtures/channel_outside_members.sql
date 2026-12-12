-- One viewer's channels with members from outside the viewer's team and work
-- domain (a customer, and a member on free.example, which a test lists as a
-- free-mail domain), beside members the viewer knows (a teammate on another
-- domain, a colleague on the viewer's domain) and an agent, for the
-- outside-member rule of channel name search.
INSERT INTO macro_user (id, username, email, stripe_customer_id)
VALUES
    ('d0000000-0000-0000-0000-000000000000', 'viewer', 'viewer@example.com', 'cus_om_viewer'),
    ('d0000000-0000-0000-0000-000000000001', 'tess', 'tess@partner.example', 'cus_om_tess'),
    ('d0000000-0000-0000-0000-000000000002', 'colin', 'colin@example.com', 'cus_om_colin'),
    ('d0000000-0000-0000-0000-000000000003', 'ana', 'ana@copper.example', 'cus_om_ana'),
    ('d0000000-0000-0000-0000-000000000004', 'fay', 'fay@free.example', 'cus_om_fay'),
    ('d0000000-0000-0000-0000-000000000005', 'robot', 'robot@helpers.invalid', 'cus_om_robot'),
    ('d0000000-0000-0000-0000-000000000006', 'cara', 'Cara@Example.com', 'cus_om_cara');

INSERT INTO "User" (id, email, macro_user_id)
VALUES
    ('macro|viewer@example.com', 'viewer@example.com', 'd0000000-0000-0000-0000-000000000000'),
    ('macro|tess@partner.example', 'tess@partner.example', 'd0000000-0000-0000-0000-000000000001'),
    ('macro|colin@example.com', 'colin@example.com', 'd0000000-0000-0000-0000-000000000002'),
    ('macro|ana@copper.example', 'ana@copper.example', 'd0000000-0000-0000-0000-000000000003'),
    ('macro|fay@free.example', 'fay@free.example', 'd0000000-0000-0000-0000-000000000004'),
    ('macro|robot@helpers.invalid', 'robot@helpers.invalid', 'd0000000-0000-0000-0000-000000000005'),
    ('macro|Cara@Example.com', 'Cara@Example.com', 'd0000000-0000-0000-0000-000000000006');

INSERT INTO macro_user_info (macro_user_id, first_name, last_name)
VALUES
    ('d0000000-0000-0000-0000-000000000000', 'Vera', 'Viewer'),
    ('d0000000-0000-0000-0000-000000000001', 'Tess', 'Teammate'),
    ('d0000000-0000-0000-0000-000000000002', 'Colin', 'Colleague'),
    ('d0000000-0000-0000-0000-000000000003', 'Ana', 'Customer'),
    ('d0000000-0000-0000-0000-000000000004', 'Fay', 'Freemail'),
    ('d0000000-0000-0000-0000-000000000005', 'Rob', 'Agent'),
    ('d0000000-0000-0000-0000-000000000006', 'Cara', 'Casing');

INSERT INTO team (id, name, owner_id)
VALUES ('d2000000-0000-0000-0000-000000000001', 'Viewer team', 'macro|viewer@example.com');

INSERT INTO team_user (user_id, team_id, team_role)
VALUES
    ('macro|viewer@example.com', 'd2000000-0000-0000-0000-000000000001', 'owner'),
    ('macro|tess@partner.example', 'd2000000-0000-0000-0000-000000000001', 'member');

INSERT INTO comms_channels (id, name, channel_type, owner_id, created_at, updated_at)
VALUES
    ('d1000000-0000-0000-0000-000000000001', 'Support x north', 'private', 'macro|viewer@example.com', '2024-01-01 10:00:00+00', '2024-12-01 10:00:00+00'),
    ('d1000000-0000-0000-0000-000000000002', 'Support x info', 'public', 'macro|viewer@example.com', '2024-01-01 10:00:00+00', '2024-12-02 10:00:00+00'),
    ('d1000000-0000-0000-0000-000000000003', NULL, 'private', 'macro|viewer@example.com', '2024-01-01 10:00:00+00', '2024-12-03 10:00:00+00'),
    ('d1000000-0000-0000-0000-000000000004', NULL, 'direct_message', 'macro|viewer@example.com', '2024-01-01 10:00:00+00', '2024-12-04 10:00:00+00'),
    ('d1000000-0000-0000-0000-000000000005', 'Old support', 'private', 'macro|viewer@example.com', '2024-01-01 10:00:00+00', '2024-12-05 10:00:00+00'),
    ('d1000000-0000-0000-0000-000000000006', 'Casing check', 'private', 'macro|viewer@example.com', '2024-01-01 10:00:00+00', '2024-12-06 10:00:00+00');

INSERT INTO comms_channel_participants (channel_id, role, user_id, left_at)
VALUES
    -- A support channel: the customer beside a teammate and a colleague.
    ('d1000000-0000-0000-0000-000000000001', 'owner', 'macro|viewer@example.com', NULL),
    ('d1000000-0000-0000-0000-000000000001', 'member', 'macro|tess@partner.example', NULL),
    ('d1000000-0000-0000-0000-000000000001', 'member', 'macro|colin@example.com', NULL),
    ('d1000000-0000-0000-0000-000000000001', 'member', 'macro|ana@copper.example', NULL),
    -- A free-mail member and an agent.
    ('d1000000-0000-0000-0000-000000000002', 'owner', 'macro|viewer@example.com', NULL),
    ('d1000000-0000-0000-0000-000000000002', 'member', 'macro|fay@free.example', NULL),
    ('d1000000-0000-0000-0000-000000000002', 'member', 'macro|robot@helpers.invalid', NULL),
    -- An unnamed group and a DM with the customer: named after the people.
    ('d1000000-0000-0000-0000-000000000003', 'owner', 'macro|viewer@example.com', NULL),
    ('d1000000-0000-0000-0000-000000000003', 'member', 'macro|ana@copper.example', NULL),
    ('d1000000-0000-0000-0000-000000000004', 'owner', 'macro|viewer@example.com', NULL),
    ('d1000000-0000-0000-0000-000000000004', 'member', 'macro|ana@copper.example', NULL),
    -- The customer left this one.
    ('d1000000-0000-0000-0000-000000000005', 'owner', 'macro|viewer@example.com', NULL),
    ('d1000000-0000-0000-0000-000000000005', 'member', 'macro|ana@copper.example', '2024-06-01 10:00:00+00'),
    -- A colleague on the viewer's domain whose id was stored in mixed case.
    ('d1000000-0000-0000-0000-000000000006', 'owner', 'macro|viewer@example.com', NULL),
    ('d1000000-0000-0000-0000-000000000006', 'member', 'macro|Cara@Example.com', NULL);
