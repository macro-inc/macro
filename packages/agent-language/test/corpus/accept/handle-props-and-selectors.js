// Handle props and sync selectors (no await on sync methods).
const channelId = macro.channels.byId("c-1").id;
const url = macro.channels.byId("c-1").webUrl();
const msgUrl = macro.channels.byId("c-1").message("m-1").channel().webUrl();
const count = (await macro.documents.recentlyDeleted()).length;
return `${channelId} ${url} ${msgUrl} ${count}`;
