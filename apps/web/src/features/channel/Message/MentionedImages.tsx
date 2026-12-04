import {
  ImageDocumentCard,
  ImageDocumentCardPlaceholder,
} from '@core/component/ImageDocumentCard';
import {
  fileTypeToResolvedBlockName,
  verifyBlockName,
} from '@core/constant/allBlocks';
import {
  type DocumentMentionRef,
  getDocumentMentions,
} from '@core/util/documentMentions';
import { isAccessiblePreviewItem, useItemPreview } from '@queries/preview';
import { blockNameToItemType } from '@service-storage/itemType';
import { createMemo, For, Show } from 'solid-js';

/** Mentions that can resolve to a stored document; channels, chats, and the like never unfurl. */
function isDocumentMention(mention: DocumentMentionRef): boolean {
  return blockNameToItemType(verifyBlockName(mention.blockName)) === 'document';
}

/**
 * Whether the mention itself says it points at an image: its `blockName` is
 * the image block or an image file type (the SDK writes the file type).
 */
function isImageMention(mention: DocumentMentionRef): boolean {
  return fileTypeToResolvedBlockName(mention.blockName) === 'image';
}

function MentionedImage(props: {
  documentId: string;
  mention: DocumentMentionRef;
}) {
  // Same preview the mention chip in the text fetches, so this adds no request.
  // Keyed by the id alone, so re-parsing the message keeps the subscription.
  const documentId = props.documentId;
  const [item] = useItemPreview(() => ({ id: documentId, type: 'document' }));
  const image = () => {
    const preview = item();
    if (!isAccessiblePreviewItem(preview) || preview.type !== 'document') {
      return;
    }
    if (fileTypeToResolvedBlockName(preview.fileType) !== 'image') return;
    return preview;
  };
  // A mention that names an image holds a placeholder of its card from the
  // first frame, so the message doesn't grow when the preview resolves. The
  // placeholder fetches and opens nothing: only the preview says the
  // document is a readable image, and it can still take the card away. A
  // mention that doesn't say what it points at shows once the preview does.
  const held = () => item().loading && isImageMention(props.mention);
  const fileName = () =>
    image()?.name || props.mention.documentName || documentId;

  return (
    <Show when={image() || held()}>
      <div class="mt-2 min-w-0 max-w-full">
        <Show
          when={image()}
          fallback={<ImageDocumentCardPlaceholder fileName={fileName()} />}
        >
          <ImageDocumentCard documentId={documentId} fileName={fileName()} />
        </Show>
      </div>
    </Show>
  );
}

/**
 * Image documents mentioned in a message, shown as inline previews beneath
 * its text. The mention chip in the text stays; this is what the chip
 * points at, so a generated or shared picture is seen without opening it.
 */
export function MentionedImages(props: { content: string }) {
  const mentions = createMemo(() =>
    getDocumentMentions(props.content).filter(isDocumentMention)
  );
  // Keyed by id, so a card stays mounted when the content is re-parsed.
  const documentIds = createMemo(() =>
    mentions().map((mention) => mention.documentId)
  );
  const mention = (documentId: string): DocumentMentionRef =>
    mentions().find((each) => each.documentId === documentId) ?? {
      documentId,
    };

  return (
    <Show when={documentIds().length > 0}>
      <div class="flex flex-wrap gap-x-2" data-message-mentioned-images>
        <For each={documentIds()}>
          {(documentId) => (
            <MentionedImage
              documentId={documentId}
              mention={mention(documentId)}
            />
          )}
        </For>
      </div>
    </Show>
  );
}
