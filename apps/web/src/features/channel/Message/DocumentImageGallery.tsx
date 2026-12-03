import type { MediaItem } from '@channel/Media/media-items';
import { fileTypeToResolvedBlockName } from '@core/constant/allBlocks';
import { fireAndForget } from '@core/util/fireAndForget';
import { isAccessiblePreviewItem, useItemPreview } from '@queries/preview';
import {
  fetchBinaryDocumentBlob,
  useBinaryDocumentQuery,
} from '@queries/storage/binary-document';
import { createMemo, createSignal, mapArray, Show } from 'solid-js';
import { MediaPreview } from './MediaPreview';

/** One attached document, as the gallery sees it. */
type DocumentImage = {
  id: string;
  /** An image the viewer can open, still shown inline. */
  shown: () => boolean;
  /** Its tile, once its file has a URL. */
  item: () => MediaItem | undefined;
  onError: () => void;
  onLoad: () => void;
};

/**
 * Shows the image documents attached to a message inline, in one gallery like
 * uploaded images. Agents attach images they make as documents, so without
 * this they appear only as file chips. Other documents render nothing here;
 * the message keeps every document's chip either way.
 *
 * Document images carry no size, so each tile is a fixed square from its
 * first frame, a placeholder until its URL arrives: the message keeps its
 * height while they load, and the channel doesn't move under the reader.
 */
export function DocumentImageGallery(props: { documentIds: string[] }) {
  const images = mapArray(() => props.documentIds, createDocumentImage);
  const shown = createMemo(() => images().filter((image) => image.shown()));
  const items = createMemo(() =>
    shown().flatMap((image) => image.item() ?? [])
  );
  const find = (id: string) => images().find((image) => image.id === id);

  return (
    <Show when={shown().length > 0}>
      <MediaPreview
        items={items()}
        placeholders={shown().length - items().length}
        onError={(id) => find(id)?.onError()}
        onLoad={(id) => find(id)?.onLoad()}
      />
    </Show>
  );
}

function createDocumentImage(documentId: string): DocumentImage {
  // Same preview the attachment chip fetches, so this adds no request.
  const [preview] = useItemPreview(() => ({
    id: documentId,
    type: 'document',
  }));
  const isImage = () => {
    const item = preview();
    return (
      isAccessiblePreviewItem(item) &&
      fileTypeToResolvedBlockName(item.fileType) === 'image'
    );
  };
  const location = useBinaryDocumentQuery(() => (isImage() ? documentId : ''));

  // The query signs a new URL on every refetch, and a new src reloads the
  // image, so a message scrolled back into view would blank and reload.
  // Keep the URL the image loaded from and move to a newer one only after
  // that URL failed, which is how an expired one shows up. A fresh URL that
  // fails before it ever loaded leaves the chip alone; one that loaded and
  // expires later gets refreshed again.
  const [failedUrl, setFailedUrl] = createSignal<string>();
  const [gaveUp, setGaveUp] = createSignal(false);
  const shownUrl = createMemo<string | undefined>((shown) => {
    // A pending query's data read suspends the message list.
    const latest = location.isSuccess ? location.data : undefined;
    if (shown === undefined || shown === failedUrl()) return latest;
    return shown;
  });

  const item = createMemo<MediaItem | undefined>(() => {
    const url = shownUrl();
    if (!url) return undefined;
    return {
      id: documentId,
      src: url,
      fullSrc: url,
      kind: 'image',
      getBlob: () => fetchBinaryDocumentBlob(documentId),
    };
  });

  const retryWithFreshUrl = () => {
    const url = shownUrl();
    const failed = failedUrl();
    // The failed URL can report again while its replacement is on its way.
    if (failed === url) return;

    if (failed !== undefined) {
      setGaveUp(true);
      return;
    }

    setFailedUrl(url);
    fireAndForget(location.refetch(), 'document-image-refetch');
  };

  return {
    id: documentId,
    // A URL storage refused for good leaves the chip alone, as a failed
    // image does, rather than a spinner that never resolves.
    shown: () => isImage() && !gaveUp() && !(location.isError && !shownUrl()),
    item,
    onError: retryWithFreshUrl,
    onLoad: () => setFailedUrl(undefined),
  };
}
