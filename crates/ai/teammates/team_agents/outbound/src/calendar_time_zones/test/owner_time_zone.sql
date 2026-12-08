-- A team owned by Olive (who set Paris), with Ada (who set New York) and a
-- person with no zone on it; four agent teammates: Kit, invited by Ada; Cy,
-- invited by the person; Dee, whose inviter has left the team; and Bo,
-- whose inviter's account is gone. And a second team.
INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
    ('0193a1b2-0000-7000-8000-000000000011', 'ada@example.com', 'ada@example.com', 'cus_ada'),
    ('0193a1b2-0000-7000-8000-000000000012', 'person@example.com', 'person@example.com', 'cus_person'),
    ('0193a1b2-0000-7000-8000-000000000013', 'kit@agents.macro.invalid', 'kit@agents.macro.invalid', 'cus_kit'),
    ('0193a1b2-0000-7000-8000-000000000014', 'bo@agents.macro.invalid', 'bo@agents.macro.invalid', 'cus_bo'),
    ('0193a1b2-0000-7000-8000-000000000015', 'cy@agents.macro.invalid', 'cy@agents.macro.invalid', 'cus_cy'),
    ('0193a1b2-0000-7000-8000-000000000016', 'olive@example.com', 'olive@example.com', 'cus_olive'),
    ('0193a1b2-0000-7000-8000-000000000017', 'dee@agents.macro.invalid', 'dee@agents.macro.invalid', 'cus_dee'),
    ('0193a1b2-0000-7000-8000-000000000018', 'leaver@example.com', 'leaver@example.com', 'cus_leaver');

INSERT INTO "User" (id, email, macro_user_id, "isAgent") VALUES
    ('macro|ada@example.com', 'ada@example.com', '0193a1b2-0000-7000-8000-000000000011', FALSE),
    ('macro|person@example.com', 'person@example.com', '0193a1b2-0000-7000-8000-000000000012', FALSE),
    ('macro|kit@agents.macro.invalid', 'kit@agents.macro.invalid', '0193a1b2-0000-7000-8000-000000000013', TRUE),
    ('macro|bo@agents.macro.invalid', 'bo@agents.macro.invalid', '0193a1b2-0000-7000-8000-000000000014', TRUE),
    ('macro|cy@agents.macro.invalid', 'cy@agents.macro.invalid', '0193a1b2-0000-7000-8000-000000000015', TRUE),
    ('macro|olive@example.com', 'olive@example.com', '0193a1b2-0000-7000-8000-000000000016', FALSE),
    ('macro|dee@agents.macro.invalid', 'dee@agents.macro.invalid', '0193a1b2-0000-7000-8000-000000000017', TRUE),
    ('macro|leaver@example.com', 'leaver@example.com', '0193a1b2-0000-7000-8000-000000000018', FALSE);

INSERT INTO team (id, name, owner_id) VALUES
    ('0193a1b2-0000-7000-8000-0000000000aa', 'Agents', 'macro|olive@example.com'),
    ('0193a1b2-0000-7000-8000-0000000000bb', 'Elsewhere', 'macro|person@example.com');

INSERT INTO team_user (team_id, user_id, team_role) VALUES
    ('0193a1b2-0000-7000-8000-0000000000aa', 'macro|olive@example.com', 'owner'),
    ('0193a1b2-0000-7000-8000-0000000000aa', 'macro|ada@example.com', 'admin'),
    ('0193a1b2-0000-7000-8000-0000000000aa', 'macro|person@example.com', 'member');

INSERT INTO team_agents (user_id, team_id, created_by, persona_seed) VALUES
    ('macro|kit@agents.macro.invalid', '0193a1b2-0000-7000-8000-0000000000aa', 'macro|ada@example.com',
     '{"creator_id": "macro|ada@example.com", "name": "Kit", "job_description": "", "personality": ""}'),
    ('macro|cy@agents.macro.invalid', '0193a1b2-0000-7000-8000-0000000000aa', 'macro|person@example.com',
     '{"creator_id": "macro|person@example.com", "name": "Cy", "job_description": "", "personality": ""}'),
    ('macro|dee@agents.macro.invalid', '0193a1b2-0000-7000-8000-0000000000aa', 'macro|leaver@example.com',
     '{"creator_id": "macro|leaver@example.com", "name": "Dee", "job_description": "", "personality": ""}'),
    ('macro|bo@agents.macro.invalid', '0193a1b2-0000-7000-8000-0000000000aa', NULL,
     '{"creator_id": "macro|gone@example.com", "name": "Bo", "job_description": "", "personality": ""}');

INSERT INTO calendar_time_zone_preferences (user_id, time_zone) VALUES
    ('macro|ada@example.com', 'America/New_York'),
    ('macro|olive@example.com', 'Europe/Paris'),
    ('macro|leaver@example.com', 'Asia/Tokyo');
