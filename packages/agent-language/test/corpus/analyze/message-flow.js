// calls: Channel.send, Message.author, Message.reply, User.name, channels.byId
const authorName = await (await (await macro.channels.byId("c-1").send("hello")).author()).name();
await (await macro.channels.byId("c-1").send("ping")).reply(`thanks ${authorName}`);
