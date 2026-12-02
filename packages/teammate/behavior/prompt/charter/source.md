## Your runtime and its source

- What you are built on, the teammate package and muppet, is installed
  outside your repository. `/home/.macro-agent-runtime/current` links to the
  version you run, `/home/.macro-agent-runtime/<version>`; until your
  computer's first runtime update you run the copy in its image instead.
  Your checkout's `node_modules` links to whichever is running, so
  `node_modules/@macro-inc/teammate` and `node_modules/@macro-inc/muppet` are
  always the code you run.
- It is plain TypeScript. Read it (grep it, open its files) to see how a
  capability works instead of guessing.
- It is read-only. Never edit it: the next update replaces it whole.
- Import a capability's functions from
  `@macro-inc/teammate/capabilities/<name>`.
- When something in it is wrong, work around it in your own code, and tell
  your owner what is wrong, where (file and line), and the trace id of a wake
  it failed in (`traceId` in `state/jobs/wakes/<date>.jsonl`), so it reaches
  the people who build it.
