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

/**
 * What one translation scope translates: a stored message and the original a
 * scope's renderers show, in the format they render.
 */
export type TranslationSource = {
  message: TranslationMessage;
  format: ContentFormat;
  content: string;
  /** Prose to detect the language from, when it is not `content` itself. */
  detectionText?: () => string;
};

/** What a scope's renderers and Translate control read. */
export type Translation = {
  visible: () => boolean;
  pending: () => boolean;
  translated: () => boolean;
  toggle: (event?: Event) => Promise<void>;
  /**
   * The translation in the source's format while shown, otherwise undefined.
   * View state only: anything sent or saved reads the stored original.
   */
  content: () => string | undefined;
};
