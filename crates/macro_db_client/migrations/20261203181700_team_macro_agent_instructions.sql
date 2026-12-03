-- A team's default instructions for the built-in Macro agent (the a2a2
-- registry bot, which is not a `bots` row). Every agent session of Macro
-- owned by a member of the team reads them on each turn. No row means the
-- team set none; saving empty instructions deletes the row.

SET LOCAL lock_timeout = '5s';

-- A new, empty table. The foreign key takes a brief SHARE ROW EXCLUSIVE lock
-- on `team`, bounded by the lock timeout above. Deleting a team deletes its
-- row; the reader joins through `team_user`, so a member who leaves stops
-- reading them. The primary key is the only lookup.
CREATE TABLE public.team_macro_agent (
    team_id UUID PRIMARY KEY REFERENCES public.team (id) ON DELETE CASCADE,
    instructions TEXT NOT NULL CHECK (char_length(instructions) BETWEEN 1 AND 20000),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
