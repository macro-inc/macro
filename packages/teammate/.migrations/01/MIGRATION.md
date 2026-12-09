---
number: 1
title: Remove obsolete model settings
why: The runtime loads model roles from config/models.json.
owner_message: >-
  I removed the old model and thinking keys from agent.json. The runtime
  already takes model role overrides from config/models.json.
touches: [agent.json]
ask_owner: false
reversible: true
---

Remove the unused `model` and `thinking` keys from `agent.json`. Keep the
remaining settings and any existing `config/models.json` overrides.
