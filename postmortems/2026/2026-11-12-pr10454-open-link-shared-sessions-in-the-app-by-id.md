---
pr: 10454
title: "fix(agents): open link-shared sessions in the app by id"
date: 2026-11-12
area: "agents"
crates:
  - "soup"
paths:
  - "crates/soup/AGENTS.md"
  - "crates/soup/src/outbound/pg_soup_repo/agent_session.rs"
  - "crates/soup/src/outbound/pg_soup_repo/agent_session/test.rs"
severity: user-facing
source: backfilled
---

# fix(agents): open link-shared sessions in the app by id

[#10454](https://github.com/macro-inc/macro/pull/10454), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

A session shared with a public (or team) link opened for nobody but its
grantees in the app. The session's REST read counts the link share, so the
row loaded, but the app reads the log through GraphQL `agentSession`, which
hydrates through the Soup agent-session leg. That leg admitted only
`entity_access` grants and the thread parent's, so the log came back null and
the app showed "You don't have access to this session". Explicit team shares
worked because they write `entity_access` rows.

## Fix

- The Soup agent-session leg counts the session's link share, with the REST
  read's rules (public: anyone signed in; team: the owner's current
  teammates; no level: no one), for sessions named by id: `by_ids` and the
  named-id arm of `cursor_soup` that GraphQL `agentSession` and the log
  subscription load through.
- Broad lists (Home, Recent, the agents sidebar, search) still use session
  grants only, so a link share adds the session to no one's list. Opening
  a session records a frecency event, but the frecency page reads only
  documents, chats and projects, so it does not surface there either. The
  one list it can join is the viewer's own Favorites: favorited ids are
  named by id, so a session someone favorited through its link stays in
  their Favorites while the link admits them.
- The access level the app acts on still comes from the REST row
  (`canEdit`), so a view link gives view and an edit link gives edit.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
