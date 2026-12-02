// refuse: T5
const fallback = null;
await (fallback || macro.tasks.byId("t-1")).delete();
