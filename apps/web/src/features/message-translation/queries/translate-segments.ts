import { translateSegments as requestTranslation } from '@service-cognition/translation';
import { err, ok } from 'neverthrow';
import { z } from 'zod';
import { validTranslation } from '../core/segments';
import type { TranslateSegments } from '../core/translation';

const TranslationResponse = z.array(z.string());

export const translateSegments: TranslateSegments = async (
  message,
  pieces,
  language,
  signal
) => {
  const result = await requestTranslation(
    { message, pieces, targetLanguage: language },
    { signal }
  );
  if (result.isErr()) return err({ kind: 'request' });
  const parsed = TranslationResponse.safeParse(result.value);
  if (!parsed.success || parsed.data.length !== pieces.length) {
    return err({ kind: 'invalid-response' });
  }
  if (
    !parsed.data.every((value, index) => validTranslation(pieces[index], value))
  ) {
    return err({ kind: 'invalid-response' });
  }
  return ok(parsed.data);
};
