// refuse: T4
const ids = ["a", "b"];
await macro.tasks.create({ x: ids.map((id) => ids.map((j) => macro.tasks.create({}))) });
