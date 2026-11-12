import { translateSegments as requestTranslation } from '@service-cognition/translation';
import { err, ok } from 'neverthrow';
import { z } from 'zod';
import type { TranslateSegments } from '../core/translation';

const TranslationResponse = z.array(z.string());

export const translateSegments: TranslateSegments = async (
  segments,
  language,
  signal
) => {
  const result = await requestTranslation(
    { segments, targetLanguage: language },
    { signal }
  );
  if (result.isErr()) return err({ kind: 'request' });
  const parsed = TranslationResponse.safeParse(result.value);
  if (!parsed.success || parsed.data.length !== segments.length) {
    return err({ kind: 'invalid-response' });
  }
  return ok(parsed.data);
};
