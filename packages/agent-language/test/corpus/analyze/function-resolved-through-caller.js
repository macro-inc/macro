// calls: Channel.delete, channels.byId
const remove = async (thing) => {
  await thing.delete();
};
const removeTwice = async (other) => {
  await remove(other);
  await remove(other);
};
await removeTwice(macro.channels.byId("c-1"));
