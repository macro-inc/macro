// calls: Document.comments, documents.byId, tasks.create, tasks.findSimilar
await macro.tasks.create({
  name: "Follow up",
  similar: await macro.tasks.findSimilar("follow up"),
  thread: await macro.documents.byId("d-1").comments(),
});
