// refuse: T5
for (const { task } of await macro.tasks.findSimilar("x")) {
  await task.delete();
}
