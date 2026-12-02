// calls: User.dm, channels.dm, users.byId
await macro.channels.dm({ users: ["u-1"] });
await macro.users.byId("u-1").dm();
