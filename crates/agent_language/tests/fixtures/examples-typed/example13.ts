// Apply a wording fix to three documents and report which edits failed.
export async function main({ macro }: CodeContext) {
  const ids = ['d-1', 'd-2', 'd-3'];
  const results = [];
  for (const id of ids) {
    const doc = macro.documents.byId(id);
    try {
      await doc.edit('Replace "Q4" with "Q1" everywhere.', { fast: true });
      results.push({ id, ok: true, error: null });
    } catch (error) {
      results.push({ id, ok: false, error: error instanceof Error ? error.message : String(error) });
    }
  }
  return { data: { results, failed: results.filter((result) => !result.ok).length } };
}
