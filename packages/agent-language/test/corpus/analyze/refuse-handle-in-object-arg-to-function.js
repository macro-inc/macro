// refuse: T5
const run = async (box) => {
  await box.task.delete();
};
await run({ task: macro.tasks.byId("t-1") });
