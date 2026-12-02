// calls: Channel.leave, Document.restore, Task.completed, Task.logTime, User.isAgent, channels.byId, documents.byId, tasks.byId, tasks.summaries, users.byId
const flag = false;
if (flag) {
  await macro.tasks.byId("t-1").logTime(30);
} else if (Date.now() < 0) {
  await macro.documents.byId("d-1").restore();
} else {
  const done = await macro.tasks.byId("t-2").completed();
}
for (const id of []) {
  await macro.channels.byId(id).leave();
}
try {
  throw "boom";
} catch (err) {
  const agent = await macro.users.byId("u-1").isAgent();
}
const cached = "hit";
const list = cached ?? (await macro.tasks.summaries());
return flag ? null : list;
