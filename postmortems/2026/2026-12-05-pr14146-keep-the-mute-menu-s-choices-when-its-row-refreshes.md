---
pr: 14146
title: "fix(notifications): keep the mute menu's choices when its row refreshes"
date: 2026-12-05
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/notifications/components/NotificationMuteMenu.tsx"
severity: user-facing
source: written
---

# fix(notifications): keep the mute menu's choices when its row refreshes

[#14146](https://github.com/macro-inc/macro/pull/14146), merged 2026-12-05.

## Symptom

Enter on a Mute choice in a row's menu sometimes did nothing: the menu stayed
open and nothing was muted. The channels end-to-end test UNR-06 failed this way
in 11 of 239 runs on `main` pushes from 2026-12-02 to 2026-12-05.

## Root cause

`NotificationMuteMenu` drew its choices with `<For each={muteOptions(props)}>`.
`muteOptions` makes new objects on every call, and the row menu passes new props
whenever data its actions read changes, such as the row, the muted list or
favorites. `For` keys by object, so each refresh removed every choice and drew
new ones. The choice a person had reached with the keyboard went, with the
focus, and Enter reached no item.

A page refreshes all of these about two seconds after it opens, when the cache's
permission generation changes. The test opens the menu in that window; a person
can hit it whenever the row or their mutes change while the menu is open.

## Fix

The menu and the phone page draw the choices with `Key` from
`@solid-primitives/keyed`, by the choice's id, as the row menu draws its
actions. A refresh updates each item in place: its label, deadline, check and
the handler it calls. Keying by position instead would make Enter run the
neighbouring choice when Only @mentions comes or goes above it.

## How it was found

Traces of the five most recent UNR-06 failures. In each, the "Until I turn it
off" item was drawn again while the submenu was open (the snapshots show 3 to 8
ids for it), the last time between Playwright focusing it and pressing Enter.
No mute request followed, and the menu was still open when the test timed out.

## Prevention

`SoupEntityActionsMenu.test.tsx` opens a row menu's Mute submenu, focuses a
choice and passes the menu new props: the choice must stay the focused element
and Enter must run the new handler, also when Only @mentions comes in above it.
A third test does the same for a tap on the phone page. All three fail on the
old code. UNR-06 in the channels end-to-end suite covers the whole path.

## Prior art

None found. The channels test harness already noted that a row menu is drawn
again when its row changes (`chooseFromRowMenu`), and retries the menu for it.
