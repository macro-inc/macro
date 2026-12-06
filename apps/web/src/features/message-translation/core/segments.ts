// Keep aligned with the server budget documented in this feature's AGENTS.md.
export const MAX_BATCH_CHARACTERS = 12_000;

/** Budget compact JSON characters, including markup, escaping, and array punctuation. */
export function blockBatches(blocks: readonly string[]): string[][] {
  const batches: string[][] = [];
  let batch: string[] = [];
  let characters = 2;
  for (const block of blocks) {
    const size = JSON.stringify(block).length;
    if (batch.length && characters + size + 1 > MAX_BATCH_CHARACTERS) {
      batches.push(batch);
      batch = [];
      characters = 2;
    }
    characters += size + (batch.length ? 1 : 0);
    batch.push(block);
  }
  if (batch.length) batches.push(batch);
  return batches;
}
