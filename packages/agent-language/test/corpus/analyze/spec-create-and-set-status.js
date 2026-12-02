// calls: Task.setStatus, tasks.byId, tasks.create
await macro.tasks.create({ name: "Write the spike", markdown: "Grammar first" });
await macro.tasks.byId("t-1").setStatus("done");
