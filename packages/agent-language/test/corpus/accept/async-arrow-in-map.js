// An async block-bodied arrow as a data .map callback, awaited through Promise.all.
const ids = ["d-1", "d-2"];
const names = await Promise.all(
  ids.map(async (docId) => {
    const n = await macro.documents.byId(docId).name();
    return `${docId}: ${n}`;
  }),
);
return names;
