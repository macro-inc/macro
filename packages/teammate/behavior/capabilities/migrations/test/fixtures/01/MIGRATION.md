---
number: 1
title: 'config/greeting.json: rename "hello" to "greeting"'
why: The runtime reads "greeting" and ignores "hello".
requires: '>=0.2.0'   # a test fixture; no runtime reads it
touches: [config/greeting.json]
ask_owner: true
reversible: true
---

Your greeting settings name the greeting `hello`; the runtime now calls it
`greeting`. This renames the key and keeps its value.
