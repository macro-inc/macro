// calls: Document.restore, documents.recentlyDeleted
const count = (await macro.documents.recentlyDeleted()).length;
const restored = await Promise.all(
  (await macro.documents.recentlyDeleted()).map(async (doc) => {
    await doc.restore();
    return doc.id;
  }),
);
return { count, restored };
