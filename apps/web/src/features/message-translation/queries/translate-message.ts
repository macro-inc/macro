import { translateMessage as requestTranslation } from '@service-cognition/translation';
import { err, ok } from 'neverthrow';
import { z } from 'zod';
import type { TranslateMessage } from '../core/translation';

const TranslationResponse = z.object({
  alreadyInTarget: z.boolean(),
  format: z.enum(['markdown', 'html']),
  content: z.string().nullish(),
});

export const translateMessage: TranslateMessage = async (
  message,
  language,
  signal
) => {
  const result = await requestTranslation(
    { message, targetLanguage: language },
    { signal }
  );
  if (result.isErr()) return err({ kind: 'request' });
  const parsed = TranslationResponse.safeParse(result.value);
  if (!parsed.success) return err({ kind: 'invalid-response' });
  const { alreadyInTarget, format, content } = parsed.data;
  if (alreadyInTarget) return ok({ alreadyInTarget: true });
  if (content == null) return err({ kind: 'invalid-response' });
  return ok({ alreadyInTarget: false, format, content });
};
