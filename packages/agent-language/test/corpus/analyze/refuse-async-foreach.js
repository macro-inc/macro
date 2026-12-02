// refuse: T4
const ids = ["t-1"];
ids.forEach(async (id) => {
  await macro.tasks.byId(id).setStatus("done");
});
