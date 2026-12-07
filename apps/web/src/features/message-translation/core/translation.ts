import type { ContentFormat } from '@service-cognition/generated/schemas/contentFormat';
import type { TranslationMessage } from '@service-cognition/generated/schemas/translationMessage';
import type { Result } from 'neverthrow';

export type { ContentFormat, TranslationMessage };

export type TranslationError = {
  kind: 'request' | 'invalid-response' | 'unavailable';
};
/** The whole translated message, unless it is already in the target language. */
export type TranslationReply =
  | { alreadyInTarget: true }
  | { alreadyInTarget: false; format: ContentFormat; content: string };
export type TranslateMessage = (
  message: TranslationMessage,
  language: string,
  signal: AbortSignal
) => Promise<Result<TranslationReply, TranslationError>>;

/** What a surface reads from one message's translation. */
export type TranslationHandle = {
  visible: () => boolean;
  pending: () => boolean;
  translated: () => boolean;
  toggle: (event?: Event) => Promise<void>;
};
