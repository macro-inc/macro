import { toast } from '@core/component/Toast/Toast';
import { trackMention, untrackMention } from '@core/signal/mention';
import {
  $convertMentionToCard,
  $createAwaitNode,
  $createDocumentMentionNode,
  $isAwaitNode,
} from '@macro-inc/lexical-core';
import { createDatabase } from '@queries/storage/databases';
import {
  $createParagraphNode,
  $getNodeByKey,
  $getSelection,
  $insertNodes,
  $isRangeSelection,
  $setSelection,
  type LexicalEditor,
  type NodeKey,
} from 'lexical';
import { nanoid } from 'nanoid';
import {
  type DatabaseMountFocus,
  focusDatabaseOnMount,
} from './database-title-focus';
import {
  $restorePendingEmbedSelection,
  type PendingEmbedAnchor,
} from './pending-embed';
import type { ActionContext } from './types';

/** The name a database gets when nobody named it. */
export const UNTITLED_DATABASE_NAME = 'Untitled database';

/** Records the embed as a mention of the hosting document, where it has one. */
function trackDatabaseMention(
  context: ActionContext | undefined,
  databaseId: string
): Promise<string | undefined> {
  if (
    !context?.sourceDocumentId ||
    context.disableMentionTracking ||
    context.sourceBlockName === 'channel' ||
    context.sourceBlockName === 'chat'
  )
    return Promise.resolve(undefined);
  return trackMention(context.sourceDocumentId, 'database', databaseId);
}

/**
 * Embeds `databaseId` where a pending embed was anchored, in one update so a
 * single undo removes it. Answers the card's key, or undefined when the
 * anchor's block is gone or the editor became read-only.
 */
export async function embedDatabase(
  editor: LexicalEditor,
  params: {
    anchor: PendingEmbedAnchor;
    databaseId: string;
    name: string;
    context?: ActionContext;
    /** For a database created here: the card takes focus when it mounts. */
    mountFocus?: DatabaseMountFocus;
    /** False once a newer pick replaced this one: nothing is written then. */
    isWanted?: () => boolean;
  }
): Promise<NodeKey | undefined> {
  const isWanted = params.isWanted ?? (() => true);
  if (!isWanted()) return;
  const mentionUuid = await trackDatabaseMention(
    params.context,
    params.databaseId
  );
  let cardKey: NodeKey | undefined;
  editor.update(
    () => {
      if (!editor.isEditable() || !isWanted()) return;
      if (!$restorePendingEmbedSelection(params.anchor)) return;
      const mention = $createDocumentMentionNode({
        documentId: params.databaseId,
        documentName: params.name,
        blockName: 'database',
        mentionUuid,
      });
      $insertNodes([mention]);
      const card = $convertMentionToCard(mention);
      cardKey = card.getKey();
      if (params.mountFocus)
        focusDatabaseOnMount(editor, cardKey, params.mountFocus);
      let next = card.getNextSibling();
      if (!next) {
        next = $createParagraphNode();
        card.insertAfter(next);
      }
      if (params.mountFocus) $setSelection(null);
      else next.selectStart();
    },
    { discrete: true }
  );
  if (!cardKey && mentionUuid && params.context?.sourceDocumentId)
    await untrackMention(params.context.sourceDocumentId, mentionUuid);
  return cardKey;
}

/** Keep the insertion anchored while creation runs, even if the caret moves. */
export async function insertNewDatabase(
  editor: LexicalEditor,
  context?: ActionContext,
  placeholderKey?: NodeKey
) {
  const pendingKey = placeholderKey;
  if (!editor.isEditable()) {
    if (pendingKey)
      editor.update(() => {
        const placeholder = $getNodeByKey(pendingKey);
        if ($isAwaitNode(placeholder)) placeholder.remove();
      });
    return;
  }
  if (pendingKey) {
    // The user can remove the pending insert while this module downloads.
    if (!editor.read(() => $isAwaitNode($getNodeByKey(pendingKey)))) return;
  } else {
    editor.update(() => {
      const placeholder = $createAwaitNode({
        awaitId: nanoid(),
        text: 'Creating database…',
      });
      $insertNodes([placeholder]);
      placeholderKey = placeholder.getKey();
    });
  }

  let mentionUuid: string | undefined;
  let inserted = false;
  try {
    const name = UNTITLED_DATABASE_NAME;
    const created = await createDatabase({ name, source: 'slash-menu' });
    if (created.isErr()) {
      toast.failure('Your database could not be created. Try again.');
      return;
    }

    // A successful create remains a database even when its placeholder was removed.
    const present = editor.read(() =>
      placeholderKey ? $isAwaitNode($getNodeByKey(placeholderKey)) : false
    );
    if (!present || !editor.isEditable()) return;
    mentionUuid = await trackDatabaseMention(context, created.value);

    editor.update(() => {
      const placeholder = placeholderKey ? $getNodeByKey(placeholderKey) : null;
      if (!$isAwaitNode(placeholder) || !editor.isEditable()) return;
      const selection = $getSelection();
      const focused =
        $isRangeSelection(selection) &&
        selection.getNodes().some((node) => node.getKey() === placeholderKey);
      const mention = $createDocumentMentionNode({
        documentId: created.value,
        documentName: name,
        blockName: 'database',
        mentionUuid,
      });
      placeholder.replace(mention);
      const card = $convertMentionToCard(mention);
      inserted = true;
      if (!card.getNextSibling()) {
        const paragraph = $createParagraphNode();
        card.insertAfter(paragraph);
        if (focused) paragraph.selectStart();
      }
    });
  } finally {
    // Programmatic cleanup also runs when editability changes during either await.
    if (!inserted) {
      editor.update(() => {
        if (placeholderKey) $getNodeByKey(placeholderKey)?.remove();
      });
      if (mentionUuid && context?.sourceDocumentId)
        await untrackMention(context.sourceDocumentId, mentionUuid);
    }
  }
}
