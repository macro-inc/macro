// calls: Document.content, Document.name, tasks.byId
const read = (id, full) => {
  if (full) {
    return macro.tasks.byId(id).content();
  } else {
    return macro.tasks.byId(id).name();
  }
};
return await read("t-1", true);
