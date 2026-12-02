// calls: Document.rename, tasks.byId, tasks.create
await (macro.tasks.create)({ name: "parens keep this" });
await (macro.tasks).create({ name: "parens on the namespace" });
await (macro.tasks.byId("t-1")).rename("x");
await (macro.tasks.byId("t-1").rename)("y");
