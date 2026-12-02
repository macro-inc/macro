// calls: Document.name, documents.byId, tasks.byId
const label = async (item) => `${await item.name()}`;
const a = await label(macro.tasks.byId("t-1"));
const b = await label(macro.documents.byId("d-1"));
return [a, b];
