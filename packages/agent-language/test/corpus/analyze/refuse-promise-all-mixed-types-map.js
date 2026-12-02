// refuse: T5
await Promise.all(
  (await Promise.all([macro.tasks.create({ name: "a" }), macro.documents.create({ name: "b" })])).map((x) => x.rename("y")),
);
