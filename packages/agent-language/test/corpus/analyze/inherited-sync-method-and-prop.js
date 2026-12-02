// calls: Document.webUrl, tasks.byId
const url = macro.tasks.byId("t-1").webUrl();
const id = macro.tasks.byId("t-1").id;
return `${id} ${url}`;
