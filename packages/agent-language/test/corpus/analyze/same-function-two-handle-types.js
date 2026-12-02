// calls: Channel.rename, Document.rename, channels.byId, tasks.byId
const retitle = async (target, title) => {
  await target.rename(title);
};
await retitle(macro.tasks.byId("t-1"), "Task title");
await retitle(macro.channels.byId("c-1"), "Channel title");
