// calls: Channel.send, Document.webUrl, channels.byId, documents.byId
const announce = async (doc, channelId) => {
  const url = doc.webUrl();
  await macro.channels.byId(channelId).send(`see ${url}`);
};
await announce(macro.documents.byId("d-1"), "c-1");
