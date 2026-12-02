// calls: Channel.message, Channel.webUrl, Message.channel, Message.webUrl, channels.byId
const a = macro.channels.byId("c-1").message("m-1").webUrl();
const b = macro.channels.byId("c-1").message("m-1").channel().webUrl();
return [a, b];
