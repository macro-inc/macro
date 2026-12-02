---
number: 1
title: 'config/greeting.json: rename "hello" to "greeting"'
why: The runtime reads "greeting" and ignores "hello".
owner_message: >-
  Your runtime now reads my greeting from "greeting" instead of "hello".
  Shall I rename the key in config/greeting.json? It keeps the text.
requires: '>=0.2.0'   # a test fixture; no runtime reads it
touches: [config/greeting.json]
reversible: true
---

Your greeting settings name the greeting `hello`; the runtime now calls it
`greeting`. This renames the key and keeps its value.
