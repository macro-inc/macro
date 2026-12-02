// Handles, handle lists and mixed values inside SDK arguments (T8).
await macro.tasks.create({
  name: "Review",
  assignees: [macro.users.byId("u-1"), macro.users.byId("u-2")],
  related: await macro.tasks.findSimilar("review"),
});
await macro.documents.byId("d-1").shareWithChannel(macro.channels.byId("c-1"));
