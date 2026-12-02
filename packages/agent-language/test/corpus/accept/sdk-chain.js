// Create a task and mark another one done (RULES.md section 5, first example).
await macro.tasks.create({ name: "Write the spike", markdown: "Grammar first" });
await macro.tasks.byId("t-1").setStatus("done");
