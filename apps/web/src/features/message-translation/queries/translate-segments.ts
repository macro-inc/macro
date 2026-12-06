import { translateSegments as requestTranslation } from '@service-cognition/translation';
import { err, ok } from 'neverthrow';
import { z } from 'zod';
import type { TranslateSegments } from '../core/translation';

/** Shared with the server's `MAX_BATCH_CHARACTERS`; see the feature AGENTS.md. */
export const MAX_BATCH_CHARACTERS = 12_000;

/** Fill each batch up to the JSON budget; a block over the budget goes alone. */
export function blockBatches(blocks: readonly string[]): string[][] {
  const batches: string[][] = [];
  let batch: string[] = [];
  for (const block of blocks) {
    if (
      batch.length &&
      JSON.stringify([...batch, block]).length > MAX_BATCH_CHARACTERS
    ) {
      batches.push(batch);
      batch = [];
    }
    batch.push(block);
  }
  if (batch.length) batches.push(batch);
  return batches;
}

const TranslationResponse = z.object({
  alreadyInTarget: z.boolean(),
  blocks: z.array(z.string().nullable()),
});

export const translateSegments: TranslateSegments = async (
  message,
  blocks,
  language,
  signal
) => {
  const result = await requestTranslation(
    { message, blocks, targetLanguage: language },
    { signal }
  );
  if (result.isErr()) return err({ kind: 'request' });
  const parsed = TranslationResponse.safeParse(result.value);
  if (!parsed.success || parsed.data.blocks.length !== blocks.length)
    return err({ kind: 'invalid-response' });
  return ok({
    alreadyInTarget: parsed.data.alreadyInTarget,
    translations: parsed.data.blocks,
  });
};
