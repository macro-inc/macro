// refuse: T5
await Promise.all((await macro.tasks.findSimilar("x")).map((r) => r.task.delete()));
