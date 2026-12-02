// calls: Document.comment, Document.rename, Task.slug, tasks.byId
await macro.tasks.byId("t-1").rename("Renamed");
await macro.tasks.byId("t-1").comment("inherited from Document");
return await macro.tasks.byId("t-1").slug();
