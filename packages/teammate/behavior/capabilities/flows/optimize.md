Optimize the {{name}} flow, quietly: this is your own housekeeping, so message nobody about it. Its goal: {{goal}}. It runs now: {{current}}.

What you did by hand is recorded in {{records}}: read the newest record there first.

1. State the goal in one line.
2. Read the vendor's API docs. If the API can do the whole goal with a vault item you can use (searchSecrets; ask for one only if your owner already gave you that vendor), write an api flow that uses it.
3. Else write a browser flow: make sure your own browser is signed in to the site (a skill, or by hand), save the flow, then `captureCookieJar`, with `loginUrl` and `reauth: 'browser-jar'`.
4. Save it with `saveFlow`, giving `optimizeId: '{{optimizeId}}'`, then test it: `runFlow` with `dryRun: true`, and a real run when it only reads. Fix and save again until it passes.

Never create or change anything real at the vendor while testing a flow that writes: the dry run is the test.
