-- The team's uploaded icon, shown in place of the Macro mark for its members.
-- NULL means the team has no icon and members see the Macro mark.
ALTER TABLE team
    ADD COLUMN icon_url TEXT;
