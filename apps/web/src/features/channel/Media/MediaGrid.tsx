import { FileDownloadButton } from '@core/component/FileDownload';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createFileDownload } from '@core/util/createFileDownload';
import ExpandIcon from '@icon/system/regular/arrows-out-simple.svg';
import { constrainImageDimensions } from '@macro-inc/lexical-core/utils/media';
import { Button, cn } from '@ui';
import {
  createMemo,
  createSignal,
  For,
  Index,
  Match,
  Show,
  Switch,
} from 'solid-js';
import { mediaDownloadSource } from '../queries/static-media-download';
import { MediaImage } from './MediaImage';
import { MediaImageActions } from './MediaImageActions';
import { MediaVideo } from './MediaVideo';
import type { MediaItem } from './media-items';

// Square tile size in px; keep in sync with the `size-25.5` class and THUMB_SIZE.
const ATTACHMENT_TILE_SIZE = 102;
const SINGLE_IMAGE_MAX_WIDTH = 400;
const SINGLE_IMAGE_MAX_HEIGHT = 400;
const MESSAGE_GALLERY_IMAGE_MAX_WIDTH = 200;
const MESSAGE_GALLERY_IMAGE_MAX_HEIGHT = 200;
// The `max-w-120` a message video had before it held a box.
const MESSAGE_VIDEO_MAX_SIZE = 480;
const MESSAGE_VIDEO_MIN_WIDTH = 160;
const MESSAGE_VIDEO_MIN_HEIGHT = 80;

/**
 * The box a message image takes from its first frame: its own shape when the
 * item carries a size, otherwise a square of the largest size it can take.
 * Without a box the tile would grow from the spinner's size as the file
 * loads, moving everything below it (document images carry no size).
 */
function messageImageBox(item: MediaItem | undefined, large: boolean) {
  const maxWidth = large
    ? SINGLE_IMAGE_MAX_WIDTH
    : MESSAGE_GALLERY_IMAGE_MAX_WIDTH;
  const maxHeight = large
    ? SINGLE_IMAGE_MAX_HEIGHT
    : MESSAGE_GALLERY_IMAGE_MAX_HEIGHT;
  return (
    constrainImageDimensions(
      item?.width ?? undefined,
      item?.height ?? undefined,
      maxWidth,
      maxHeight
    ) ?? {
      width: Math.min(maxWidth, maxHeight),
      height: Math.min(maxWidth, maxHeight),
    }
  );
}

/**
 * The box a message video takes from its first frame: its own shape when the
 * item carries a size, otherwise 16:9, the shape of most recordings. The
 * video plays contained in it, so its metadata never resizes the tile. A
 * very wide or tall shape still leaves room for the tile's controls.
 */
function messageVideoBox(item: MediaItem) {
  const box = constrainImageDimensions(
    item.width ?? undefined,
    item.height ?? undefined,
    MESSAGE_VIDEO_MAX_SIZE,
    MESSAGE_VIDEO_MAX_SIZE
  ) ?? {
    width: MESSAGE_VIDEO_MAX_SIZE,
    height: (MESSAGE_VIDEO_MAX_SIZE * 9) / 16,
  };
  return {
    width: Math.max(box.width, MESSAGE_VIDEO_MIN_WIDTH),
    height: Math.max(box.height, MESSAGE_VIDEO_MIN_HEIGHT),
  };
}

function MessageImageTile(props: {
  item: MediaItem;
  large: boolean;
  onOpen: () => void;
  onError?: () => void;
  onLoad?: () => void;
}) {
  const box = () => messageImageBox(props.item, props.large);

  return (
    // The button keeps the tile's size and frame; this wrapper only positions
    // the toolbar beside it, since a button can't contain buttons.
    <div class="group/media relative flex max-w-full">
      <button
        type="button"
        class="relative flex rounded-2xl border border-edge"
        style={{ width: `${box().width}px`, 'max-width': '100%' }}
        onClick={props.onOpen}
        aria-label="Open image viewer"
      >
        <MediaImage.Image
          src={props.item.src}
          previewSrc={props.item.previewSrc}
          class="max-h-[80vh] w-full select-none rounded-2xl object-contain"
          width={box().width}
          height={box().height}
          fallback={<MediaImage.Fallback fill />}
          onError={props.onError}
          onLoad={props.onLoad}
          style={{
            'aspect-ratio': `${box().width} / ${box().height}`,
            'max-width': `${box().width}px`,
          }}
        />
      </button>
      <Show when={!isTouchDevice()}>
        <MediaImageActions item={props.item} />
      </Show>
    </div>
  );
}

/**
 * A message image still waiting for its file's URL. Same frame and image box
 * as `MessageImageTile`, so the tile doesn't move when the URL arrives.
 */
function MessageImagePlaceholder(props: { large: boolean }) {
  const box = () => messageImageBox(undefined, props.large);

  return (
    <div class="flex max-w-full" data-media-placeholder>
      <div
        class="relative flex rounded-2xl border border-edge"
        style={{ width: `${box().width}px`, 'max-width': '100%' }}
      >
        <div
          class="max-h-[80vh] w-full"
          style={{
            'aspect-ratio': `${box().width} / ${box().height}`,
            'max-width': `${box().width}px`,
          }}
        />
        <div class="absolute inset-0">
          <MediaImage.Fallback fill />
        </div>
      </div>
    </div>
  );
}

function AttachmentImageTile(props: { item: MediaItem; onOpen?: () => void }) {
  return (
    // Root holds the fixed square; image and fallback both fill it (no reflow).
    <MediaImage.Root class="size-25.5">
      <MediaImage.Image
        // Small thumbnail for these ~100px boxes; src is the fallback.
        src={props.item.thumbSrc ?? props.item.src}
        previewSrc={props.item.previewSrc}
        class={cn(
          'size-full select-none rounded-2xl border border-edge object-cover',
          props.onOpen && 'hover:opacity-80'
        )}
        onOpen={props.onOpen}
        width={ATTACHMENT_TILE_SIZE}
        height={ATTACHMENT_TILE_SIZE}
        loading="lazy"
        fallback={<MediaImage.Fallback fill />}
      />
    </MediaImage.Root>
  );
}

function MessageVideoTile(props: {
  item: MediaItem;
  onOpen: () => void;
  onError?: () => void;
}) {
  const download = createFileDownload(() => mediaDownloadSource(props.item));
  const [isInlinePlaying, setIsInlinePlaying] = createSignal(false);
  const src = () => props.item.src;
  const box = () => messageVideoBox(props.item);

  return (
    <div
      class="flex min-w-0 max-w-full flex-col overflow-hidden rounded-2xl border border-edge bg-surface"
      style={{ width: `${box().width}px` }}
    >
      <div
        class="group/video relative min-h-20 min-w-0 overflow-hidden"
        style={{ 'aspect-ratio': `${box().width} / ${box().height}` }}
      >
        <Show
          when={isInlinePlaying()}
          fallback={
            <>
              <button
                type="button"
                class="absolute inset-0"
                onClick={props.onOpen}
                aria-label="Open video viewer"
              >
                <MediaVideo.Preview
                  src={props.item.src}
                  class="size-full object-contain"
                  onError={props.onError}
                />
                <MediaVideo.PlayOverlay class="[&_svg]:size-6" />
              </button>
              <button
                type="button"
                class="absolute bottom-2 left-2 rounded-md bg-surface/90 px-2 py-1 text-xs font-medium text-ink shadow-sm"
                onClick={(event) => {
                  event.stopPropagation();
                  setIsInlinePlaying(true);
                }}
              >
                Play inline
              </button>
            </>
          }
        >
          <video
            class="absolute inset-0 size-full object-contain"
            controls
            autoplay
            playsinline
            src={src()}
            onError={() => props.onError?.()}
          />
        </Show>
        <div
          class={cn(
            'absolute right-2 top-2 z-10 flex items-center rounded-full bg-surface/90 opacity-0 transition-opacity group-hover/video:opacity-100 group-focus-within/video:opacity-100 touch:opacity-100',
            download.phase() !== 'idle' && 'opacity-100'
          )}
        >
          <FileDownloadButton download={download} iconOnly />
          <Button
            variant="ghost"
            size="icon-md"
            aria-label="Open video viewer"
            tooltip="Open video viewer"
            onClick={(event) => {
              event.stopPropagation();
              props.onOpen();
            }}
          >
            <ExpandIcon class="size-4 touch:size-6 shrink-0 pointer-events-none" />
          </Button>
        </div>
      </div>
    </div>
  );
}

function AttachmentVideoTile(props: { item: MediaItem; onOpen?: () => void }) {
  return (
    <MediaVideo.Root class="size-25.5 group overflow-hidden border border-edge bg-surface">
      <MediaVideo.Preview
        src={props.item.src}
        class="size-full object-cover"
        onOpen={props.onOpen}
      />
      <MediaVideo.PlayOverlay onOpen={props.onOpen} />
    </MediaVideo.Root>
  );
}

export function MediaGrid(props: {
  items: MediaItem[];
  variant: 'message' | 'attachments';
  onOpen: (index: number) => void;
  /** An item whose file failed to load (message tiles only). */
  onError?: (id: string) => void;
  /** An image whose file loaded (message tiles only). */
  onLoad?: (id: string) => void;
  /** Message images still waiting for a URL, drawn after the items. */
  placeholders?: number;
  class?: string;
}) {
  const placeholders = () =>
    props.variant === 'message' ? (props.placeholders ?? 0) : 0;
  const hasSingleLargeImage = createMemo(
    () =>
      props.items.length + placeholders() === 1 &&
      (props.items[0]?.kind ?? 'image') === 'image'
  );

  return (
    <div
      class={cn(
        props.variant === 'attachments'
          ? 'flex flex-row flex-wrap gap-1.5'
          : 'flex flex-row flex-wrap gap-2',
        props.class
      )}
    >
      <For each={props.items}>
        {(item, index) => (
          <Switch>
            <Match when={item.kind === 'image' && props.variant === 'message'}>
              <MessageImageTile
                item={item}
                large={hasSingleLargeImage()}
                onOpen={() => props.onOpen(index())}
                onError={() => props.onError?.(item.id)}
                onLoad={() => props.onLoad?.(item.id)}
              />
            </Match>
            <Match
              when={item.kind === 'image' && props.variant === 'attachments'}
            >
              <AttachmentImageTile
                item={item}
                onOpen={() => props.onOpen(index())}
              />
            </Match>
            <Match when={item.kind === 'video' && props.variant === 'message'}>
              <MessageVideoTile
                item={item}
                onOpen={() => props.onOpen(index())}
                onError={() => props.onError?.(item.id)}
              />
            </Match>
            <Match when={true}>
              <AttachmentVideoTile
                item={item}
                onOpen={() => props.onOpen(index())}
              />
            </Match>
          </Switch>
        )}
      </For>
      <Index each={Array.from({ length: placeholders() })}>
        {() => <MessageImagePlaceholder large={hasSingleLargeImage()} />}
      </Index>
    </div>
  );
}
