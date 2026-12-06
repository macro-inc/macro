import { translateSegments as requestTranslation } from '@service-cognition/translation';
import { err, ok } from 'neverthrow';
import { z } from 'zod';
import type { TranslateSegments } from '../core/translation';

const TranslationResponse = z.array(z.string());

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
  if (!parsed.success || parsed.data.length !== blocks.length)
    return err({ kind: 'invalid-response' });
  // Each target validates its own block keys and keeps only that block's original on failure.
  return ok(parsed.data);
};
