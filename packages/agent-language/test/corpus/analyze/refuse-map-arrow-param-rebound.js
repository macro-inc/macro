// refuse: T5
await Promise.all(
  (await macro.tasks.forPullRequest("pr")).map(async (t) => {
    const alias = t;
    await alias.delete();
  }),
);
