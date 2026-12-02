// calls: Channel.send, Document.owner, Message.react, User.dm, tasks.byId
await (await (await (await macro.tasks.byId("t-1").owner()).dm()).send("hi")).react("thumbsup");
