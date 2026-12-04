// Read the start of the five most recent documents.
export async function main({ macro }: CodeContext) {
  const documents = [];
  for await (const doc of macro.documents.recent({ pageSize: 5 })) {
    documents.push({ id: doc.id, content: (await doc.content()).slice(0, 1000) });
    if (documents.length === 5) break;
  }
  return { data: { documents, coverage: 'Five recent documents' } };
}
