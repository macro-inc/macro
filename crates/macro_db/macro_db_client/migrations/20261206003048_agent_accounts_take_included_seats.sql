-- Agent accounts ("User"."isAgent") that joined a team before joins gave
-- them an included seat still hold a billed one (`seat_included = false`):
-- a team that starts paying would buy a seat for each. Mark them included,
-- but only on teams with no seats in Stripe (not paying, not enterprise, no
-- subscription): there, nothing was billed, so nothing has to be taken back.
-- A paying team's billed agent seat is corrected by hand with its Stripe
-- quantity. Rerunning changes nothing. A few dozen rows at most, each by the
-- `team_user` primary key; their locks are held only to the end of this file.
SET LOCAL lock_timeout = '3s';
SET LOCAL statement_timeout = '30s';

UPDATE team_user member
SET seat_included = TRUE
FROM "User" account, team
WHERE account.id = member.user_id
  AND account."isAgent"
  AND team.id = member.team_id
  AND NOT team.paying
  AND NOT team.enterprise
  AND team.subscription_id IS NULL
  AND NOT member.seat_included;
