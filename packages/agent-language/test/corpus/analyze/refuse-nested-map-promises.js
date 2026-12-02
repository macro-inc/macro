// refuse: T4
const ids = ["a", "b"];
ids.map((id) => ids.map((j) => macro.tasks.byId(j).delete()));
