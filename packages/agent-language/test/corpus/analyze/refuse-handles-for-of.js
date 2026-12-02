// refuse: T5
for (const t of await macro.tasks.forPullRequest("pr")) {
  await t.delete();
}
