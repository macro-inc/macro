// calls: Document.shareWithChannel, channels.byId, documents.byId, tasks.create, users.byId
await macro.tasks.create({
  name: "Review",
  assignees: [macro.users.byId("u-1"), macro.users.byId("u-2")],
  parent: { doc: macro.documents.byId("d-1") },
});
await macro.documents.byId("d-1").shareWithChannel(macro.channels.byId("c-1"));
