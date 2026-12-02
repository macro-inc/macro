// refuse: T5
const flag = true;
await (flag ? macro.tasks.byId("t-1") : macro.documents.byId("d-1")).rename("x");
