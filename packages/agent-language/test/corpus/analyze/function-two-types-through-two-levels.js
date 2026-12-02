// calls: Channel.message, Document.delete, Message.delete, channels.byId, tasks.byId
const drop = async (x) => {
  await x.delete();
};
const dropBoth = async (first, second) => {
  await drop(first);
  await drop(second);
};
await dropBoth(macro.tasks.byId("t-1"), macro.channels.byId("c-1").message("m-1"));
