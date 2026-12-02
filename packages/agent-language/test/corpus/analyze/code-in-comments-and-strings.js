// calls: tasks.summaries
// await macro.tasks.create({ name: "in a comment" });
/* await macro.channels.byId("c").delete(); */
const text = "await macro.documents.byId('d').delete()";
const tpl = `macro.users.byId("u").dm()`;
const summaries = await macro.tasks.summaries();
return [text, tpl, summaries];
