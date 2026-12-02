// refuse: D2
await (await macro.tasks.findSimilar("x"))[0].task.delete();
