// refuse: T4
const pending = macro.tasks.create({ name: "x" });
await pending;
