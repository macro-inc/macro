// calls: Task.setStatus, tasks.create
await Promise.all(
  (await Promise.all([macro.tasks.create({ name: "a" }), macro.tasks.create({ name: "b" })])).map((created) =>
    created.setStatus("open"),
  ),
);
