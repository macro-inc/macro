// calls: Document.name, documents.byId
const titleOf = async (doc) => {
  const title = await doc.name();
  return title.toUpperCase();
};
return await titleOf(macro.documents.byId("d-1"));
