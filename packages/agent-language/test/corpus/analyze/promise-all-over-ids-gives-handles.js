// calls: Document.copy, Document.rename, documents.byId
const ids = ["d-1", "d-2"];
await Promise.all(
  (await Promise.all(ids.map((id) => macro.documents.byId(id).copy()))).map((copy) => copy.rename("Copy")),
);
