// refuse: T5
const o = { t: macro.tasks.byId("1") };
await o.t.delete();
