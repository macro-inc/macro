INSERT INTO macro_user (id, username, email, stripe_customer_id)
VALUES
    ('00000000-0000-0000-0000-0000000000a1', 'one@agents.macro.invalid', 'one@agents.macro.invalid', 'cus_one'),
    ('00000000-0000-0000-0000-0000000000a2', 'two@agents.macro.invalid', 'two@agents.macro.invalid', 'cus_two');

INSERT INTO "User" (id, email, name, macro_user_id, "isAgent")
VALUES
    ('macro|one@agents.macro.invalid', 'one@agents.macro.invalid', 'One', '00000000-0000-0000-0000-0000000000a1', true),
    ('macro|two@agents.macro.invalid', 'two@agents.macro.invalid', 'Two', '00000000-0000-0000-0000-0000000000a2', true);

INSERT INTO team (id, name, owner_id)
VALUES ('00000000-0000-0000-0000-0000000000b1', 'Agents', 'macro|one@agents.macro.invalid');

INSERT INTO team_agents (user_id, team_id, persona_seed)
VALUES
    ('macro|one@agents.macro.invalid', '00000000-0000-0000-0000-0000000000b1', '{}'),
    ('macro|two@agents.macro.invalid', '00000000-0000-0000-0000-0000000000b1', '{}');
