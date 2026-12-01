/**
 * Embedding artifacts in a markdown document: `/artifact`, a pasted artifact
 * link, and a mention turned into an embed all reach
 * `EMBED_ARTIFACT_COMMAND`, which only an editor whose host nests artifacts
 * handles. Each inserts (or finds) the document card and ends by asking for
 * the props the artifact declares, as placing an embed should.
 */

import { t } from '@app/lib/i18n';
import type { ActionContext } from '@core/component/LexicalMarkdown/plugins/actions/types';
import {
  EMBED_ARTIFACT_COMMAND,
  type EmbedArtifactPayload,
} from '@core/component/LexicalMarkdown/plugins/artifact-embed';
import { enableArtifacts, isFeatureEnabled } from '@core/constant/featureFlags';
import { trackMention, untrackMention } from '@core/signal/mention';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  $convertMentionToCard,
  $createAwaitNode,
  $createDocumentMentionNode,
  $isAwaitNode,
  $isDocumentCardNode,
  type DocumentCardNode,
} from '@macro-inc/lexical-core';
import { openDialog } from '@ui';
import {
  $createParagraphNode,
  $getNodeByKey,
  $insertNodes,
  COMMAND_PRIORITY_NORMAL,
  type LexicalEditor,
  type LexicalNode,
  type NodeKey,
} from 'lexical';
import { nanoid } from 'nanoid';
import {
  decodeEmbedSettings,
  decodePropDeclarations,
  type EmbedSettings,
  encodeEmbedSettings,
} from './core/embed-settings';
import { fetchArtifact } from './queries/artifact';
import {
  ArtifactPickerDialog,
  type PickedArtifact,
} from './views/artifact-picker-dialog';
import { openArtifactPropsDialog } from './views/artifact-props-dialog';

/**
 * Change some of an artifact card's embed settings, on the card as it is now:
 * a collaborator may have changed the others since a menu or dialog opened.
 */
export function $updateArtifactEmbed(
  card: DocumentCardNode,
  patch: Partial<EmbedSettings>
) {
  const blockParams = card.getBlockParams();
  const settings = decodeEmbedSettings(blockParams);
  card.setBlockParams(
    encodeEmbedSettings(blockParams, { ...settings, ...patch })
  );
}

/** Put an artifact's card where `node` is, with a line after it to type on. */
function $replaceWithArtifactCard(
  node: LexicalNode,
  artifact: PickedArtifact,
  mentionUuid: string | undefined
): NodeKey {
  const mention = $createDocumentMentionNode({
    documentId: artifact.id,
    documentName: artifact.name,
    blockName: 'artifact',
    mentionUuid,
  });
  node.replace(mention);
  const card = $convertMentionToCard(mention);
  if (!card.getNextSibling()) card.insertAfter($createParagraphNode());
  return card.getKey();
}

function pickArtifact(): Promise<PickedArtifact | undefined> {
  let picked: PickedArtifact | undefined;
  const dialog = openDialog(ArtifactPickerDialog, {
    onPick: (artifact) => {
      picked = artifact;
    },
  });
  return dialog.closed.then(() => picked);
}

/** Ask for the props the artifact declares and save them on its card. */
async function askForProps(
  editor: LexicalEditor,
  cardKey: NodeKey,
  documentId: string
) {
  // Someone who cannot open the artifact sees the card's no-access state.
  const artifact = await fetchArtifact(documentId).catch(() => undefined);
  if (!artifact) return;
  const declarations = decodePropDeclarations(artifact.current.declares.props);
  if (declarations.length === 0) return;

  const blockParams = editor.read(() => {
    const card = $getNodeByKey(cardKey);
    return $isDocumentCardNode(card) ? card.getBlockParams() : undefined;
  });
  if (!blockParams) return;

  openArtifactPropsDialog({
    name: artifact.name,
    declarations,
    values: decodeEmbedSettings(blockParams).props,
    onSave: (props) =>
      editor.update(() => {
        const card = $getNodeByKey(cardKey);
        if ($isDocumentCardNode(card)) $updateArtifactEmbed(card, { props });
      }),
  });
}

function tracksMentions(context: ActionContext | undefined) {
  return !!context?.sourceDocumentId && !context.disableMentionTracking;
}

/** `/artifact`: hold the place, pick an artifact, then embed it there. */
async function pickAndEmbed(
  editor: LexicalEditor,
  placeholderKey: NodeKey,
  context: ActionContext | undefined
) {
  const removePlaceholder = () =>
    editor.update(() => {
      const placeholder = $getNodeByKey(placeholderKey);
      if ($isAwaitNode(placeholder)) placeholder.remove();
    });

  const picked = await pickArtifact();
  const placed = () =>
    editor.isEditable() &&
    editor.read(() => $isAwaitNode($getNodeByKey(placeholderKey)));
  if (!picked || !placed()) {
    removePlaceholder();
    return;
  }

  const sourceDocumentId = context?.sourceDocumentId;
  const mentionUuid =
    sourceDocumentId && tracksMentions(context)
      ? await trackMention(sourceDocumentId, 'document', picked.id)
      : undefined;

  let cardKey: NodeKey | undefined;
  editor.update(
    () => {
      const placeholder = $getNodeByKey(placeholderKey);
      if (!$isAwaitNode(placeholder) || !editor.isEditable()) return;
      cardKey = $replaceWithArtifactCard(placeholder, picked, mentionUuid);
    },
    { discrete: true }
  );
  if (!cardKey) {
    if (sourceDocumentId && mentionUuid) {
      await untrackMention(sourceDocumentId, mentionUuid);
    }
    return;
  }
  await askForProps(editor, cardKey, picked.id);
}

function embedArtifact(editor: LexicalEditor, payload: EmbedArtifactPayload) {
  // A mention already turned into its card.
  if (payload.cardKey && payload.documentId) {
    fireAndForget(
      askForProps(editor, payload.cardKey, payload.documentId),
      'artifact-embed'
    );
    return;
  }

  // Commands run inside an update, so the card or placeholder lands at the
  // selection now, before anything else can move it.
  const placeholder = $createAwaitNode({
    awaitId: nanoid(),
    text: t('artifacts.embedChoosing'),
  });
  $insertNodes([placeholder]);

  if (payload.documentId) {
    const documentId = payload.documentId;
    const cardKey = $replaceWithArtifactCard(
      placeholder,
      { id: documentId, name: payload.documentName ?? '' },
      undefined
    );
    fireAndForget(askForProps(editor, cardKey, documentId), 'artifact-embed');
    return;
  }

  fireAndForget(
    pickAndEmbed(editor, placeholder.getKey(), payload.context),
    'artifact-embed'
  );
}

/** Handle `EMBED_ARTIFACT_COMMAND` in an editor whose host nests artifacts. */
export function artifactEmbedPlugin() {
  return (editor: LexicalEditor) =>
    editor.registerCommand(
      EMBED_ARTIFACT_COMMAND,
      (payload) => {
        if (!isFeatureEnabled(enableArtifacts) || !editor.isEditable()) {
          return false;
        }
        embedArtifact(editor, payload);
        return true;
      },
      COMMAND_PRIORITY_NORMAL
    );
}
