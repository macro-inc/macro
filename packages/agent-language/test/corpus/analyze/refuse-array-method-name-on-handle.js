// refuse: T2
await Promise.all((await macro.tasks.forPullRequest("pr")).map((t) => t.join()));
