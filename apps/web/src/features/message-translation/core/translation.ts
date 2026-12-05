import type { TranslationMessage } from '@service-cognition/generated/schemas/translationMessage';
import type { TranslationPiece } from '@service-cognition/generated/schemas/translationPiece';
import type { Result } from 'neverthrow';

export type { TranslationMessage, TranslationPiece };

/** A snapshot of the text currently rendered by one message body. */
export type TranslationTarget = {
  pieces: readonly TranslationPiece[];
  /** Applies a partial batch without changing markup, attributes, or resources. */
  apply: (translations: readonly (string | undefined)[]) => void;
  restore: () => void;
};

export type TranslationError = {
  kind: 'request' | 'invalid-response' | 'unavailable';
};

/** Transport is injected so the controller never depends on an app client. */
export type TranslateSegments = (
  message: TranslationMessage,
  pieces: TranslationPiece[],
  language: string,
  signal: AbortSignal
) => Promise<Result<string[], TranslationError>>;
