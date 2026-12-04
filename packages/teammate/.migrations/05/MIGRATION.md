---
number: 5
title: Remove the owner's time zone from agent.json
why: The runtime reads the owner's time zone from Macro (their calendar settings, else their primary calendar) and ignores agent.json's timeZone.
owner_message: >-
  I removed the time zone from my agent.json. I now read your time zone
  from Macro: the one you set under Settings › Calendar › Time zone, else
  your primary calendar's. If neither names one, I'll ask you where you
  are when a time depends on it.
touches: [agent.json]
ask_owner: false
reversible: true
---

Remove the `timeZone` key from `agent.json`. Your owner's time zone, which
your days, budget caps and schedules follow, is Macro's answer now, shown
in every prompt's `<current_time>`; the key does nothing. Keep the remaining
settings.
