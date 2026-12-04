import { createCommand, type LexicalCommand, type NodeKey } from 'lexical';
import type { ActionContext } from './actions/types';

/**
 * Embed an artifact in the document. Only editors whose host nests artifacts
 * handle it (`features/block-artifact/embed-in-markdown.ts`), so a caller that
 * gets `false` back falls back to what it did before, such as a mention.
 *
 * - No `documentId`: pick one (`/artifact`), then insert its card.
 * - `documentId`: insert its card at the selection (a pasted link).
 * - `cardKey`: the card is already there (a mention turned into an embed).
 *
 * Each ends by asking for the props the artifact declares, if any.
 */
export type EmbedArtifactPayload = {
  documentId?: string;
  documentName?: string;
  cardKey?: NodeKey;
  context?: ActionContext;
};

export const EMBED_ARTIFACT_COMMAND: LexicalCommand<EmbedArtifactPayload> =
  createCommand('EMBED_ARTIFACT_COMMAND');
