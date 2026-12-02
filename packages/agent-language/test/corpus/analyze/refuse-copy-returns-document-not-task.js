// refuse: T2
await (await macro.tasks.byId("t-1").copy()).setStatus("done");
