// calls: Document.content, Task.timeLogged, documents.byId, tasks.byId
const text = `${await macro.documents.byId("d-1").content()}`;
const logged = JSON.stringify(await macro.tasks.byId("t-1").timeLogged());
return text.length + logged.length;
