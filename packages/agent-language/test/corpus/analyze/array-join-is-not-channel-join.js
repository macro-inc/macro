// calls: Channel.participants, channels.byId
const people = await macro.channels.byId("c-1").participants();
const names = ["a", "b"].join(", ");
return `${people.join(", ")} ${names}`;
