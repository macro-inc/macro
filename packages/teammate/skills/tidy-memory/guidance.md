Run it from the heartbeat or a weekly reflection, not in a conversation. It first removes what your memory's retention policy says is due, then, in each area past its `compactAfterEntries` in `config/memory.json`, merges entries about the same thing (at most 5 merges an area). It never touches files you didn't write with remember, and never changes the layout.

Read what it merged (`recall` the new ids) and fix anything it got wrong.
