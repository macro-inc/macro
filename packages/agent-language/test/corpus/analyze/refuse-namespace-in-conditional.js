// refuse: T1
const flag = true;
await (flag ? macro.tasks : macro.documents).create({ name: "x" });
