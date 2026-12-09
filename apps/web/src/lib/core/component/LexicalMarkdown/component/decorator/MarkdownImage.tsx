import { t } from '@app/lib/i18n';
import { DialogClosesOnNavigation } from '@components/app/mobile/close-on-navigation';
import { internalDrag } from '@core/directive/internalDragState';

false && internalDrag;

import { Lightbox } from '@core/component/Lightbox';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { displayImageUrl, isImageProxyUrl } from '@core/util/imageProxy';
import { createNativeImageSrc } from '@core/util/nativeImageSrc';
import { platformFetch } from '@core/util/platformFetch';
import ImageIcon from '@icon/system/regular/image-broken.svg';
import { Dialog } from '@kobalte/core/dialog';
import { mergeRegister } from '@lexical/utils';
import {
  $isImageNode,
  BACKGROUND_UPDATE_TAGS,
  type ImageDecoratorProps,
} from '@macro-inc/lexical-core';
import { calculateEffectiveDimensions } from '@macro-inc/lexical-core/utils/media';
import { debounce } from '@solid-primitives/scheduled';
import { cn, Layer, Skeleton, Spinner } from '@ui';
import {
  $createNodeSelection,
  $getNodeByKey,
  $setSelection,
  COMMAND_PRIORITY_LOW,
} from 'lexical';
import {
  createEffect,
  createMemo,
  createSignal,
  type JSX,
  on,
  onCleanup,
  onMount,
  Show,
  useContext,
} from 'solid-js';
import { LexicalWrapperContext } from '../../context/LexicalWrapperContext';
import type { MarkdownImageSource } from '../../context/MarkdownImageSourceContext';
import { DRAG_DATA_FORMAT } from '../../plugins/draggable-block/draggableBlockPlugin';
import {
  $upgradeDSSMediaUrl,
  getMediaUrl,
  ON_MEDIA_COMPONENT_MOUNT_COMMAND,
  UPDATE_MEDIA_SIZE_COMMAND,
  UPLOAD_MEDIA_FAILURE_COMMAND,
  UPLOAD_MEDIA_START_COMMAND,
  UPLOAD_MEDIA_SUCCESS_COMMAND,
} from '../../plugins/media';
import { removeNodeAndRestoreSelection } from '../../plugins/shared/removeNodeAndRestoreSelection';
import { MediaButtons } from './MediaButtons';
import { MediaLoadingPlaceholder } from './MediaLoadingPlaceholder';
import { ResizeHandle } from './ResizeHandle';

type ImageState = 'loading' | 'ok' | 'error';

const ImageErrors = {
  UNAUTHORIZED: 'You do not have access to this image.',
  MISSING: 'This image does not exist.',
  GONE: 'This image has been deleted.',
  FALLBACK: 'This image could not be found.',
} as const;
type ImageError = keyof typeof ImageErrors;

export function MarkdownImage(
  props: ImageDecoratorProps & {
    /** Where to load a `url` image from instead of {@link displayImageUrl}. */
    source?: MarkdownImageSource;
    /** Builds what is shown in place of the image when it fails to load. */
    errorFallback?: () => JSX.Element;
    /**
     * Sits among text, in a link or in a table cell: shown in the line at its
     * own width, capped to the line's, instead of as a centered block.
     */
    inline?: boolean;
    /** Inside a link: a click follows the link, so the image adds no actions. */
    linked?: boolean;
    /** A click opens the viewer, for read-only surfaces. */
    openOnClick?: boolean;
    /** The widest an inline image is shown, in pixels, such as a table cell's. */
    maxWidth?: number;
  }
) {
  let imageRef!: HTMLImageElement;
  let containerRef!: HTMLDivElement;

  const lexicalWrapper = useContext(LexicalWrapperContext);
  const selection = () => lexicalWrapper?.selection;
  const editor = () => lexicalWrapper?.editor;
  const interactable = () => lexicalWrapper?.isInteractable() ?? false;

  const [viewerOpen, setViewerOpen] = createSignal(false);
  const [imageHover, setImageHover] = createSignal(false);
  const [uploading, setUploading] = createSignal(props.srcType === 'local');
  const [imageDims, setImageDims] = createSignal<[number, number]>([
    props.width || 0,
    props.height || 0,
  ]);
  const [imageUrl, setImageUrl] = createSignal('');
  const [state, setState] = createSignal<ImageState>('loading');
  const [imageError, setImageError] = createSignal<ImageError | undefined>();
  // What the <img> shows: `imageUrl` itself, or in the native apps a blob of a
  // proxied image fetched with the native session.
  const shownUrl = createNativeImageSrc(imageUrl, {
    onError: () => setState('error'),
  });

  // A surface's source that authenticates by session cookie, as shown: a
  // native blob URL needs no credentials.
  const sourceCredentialed = () =>
    props.source?.credentials === true && shownUrl() === props.source.src;
  const crossOrigin = () =>
    isImageProxyUrl(shownUrl()) || sourceCredentialed()
      ? 'use-credentials'
      : 'anonymous';
  // The viewer's copy and download fetch such a source with its cookie too.
  const fetchSourceBlob = async () =>
    (await platformFetch(shownUrl(), { credentials: 'include' })).blob();

  const [scale, setScale] = createSignal(props.scale);

  // Calculate effective dimensions from props
  const effectiveDims = createMemo(() => {
    const dims = calculateEffectiveDimensions(
      imageDims()[0],
      imageDims()[1],
      props.constrainedWidth,
      props.constrainedHeight
    );
    return [dims.width, dims.height] as [number, number];
  });

  createEffect(() => {
    if (props.srcType === 'local') {
      setImageUrl(props.url);
      return;
    }
    if (props.srcType === 'url') {
      // Public CORS-enabled media loads directly; other external hosts use
      // the proxy after GitHub blob links are rewritten to the raw file host.
      setImageUrl(props.source?.src ?? displayImageUrl(props.url));
      return;
    }
    fireAndForget(
      getMediaUrl({
        type: props.srcType,
        id: props.id,
        url: props.url,
      }).then((maybeUrl) => {
        if (maybeUrl.isErr()) {
          setState('error');
          if (
            maybeUrl.isErr() &&
            maybeUrl.error.some((error) => error.code === 'UNAUTHORIZED')
          )
            setImageError('UNAUTHORIZED');
          else if (maybeUrl.error.some((error) => error.code === 'NOT_FOUND'))
            setImageError('MISSING');
          else if (
            maybeUrl.isErr() &&
            maybeUrl.error.some((error) => error.code === 'GONE')
          )
            setImageError('GONE');
          else setImageError('FALLBACK');
          return;
        }
        const url = maybeUrl.value;
        setImageUrl(url);
        if (props.srcType === 'dss') {
          editor()?.update(
            () => {
              $upgradeDSSMediaUrl(props.key, url, 'image');
            },
            { discrete: true, tag: BACKGROUND_UPDATE_TAGS }
          );
        }
      }),
      'markdown-media'
    );
  });

  const isSelectedAsNode = () => {
    const sel = selection();
    if (!sel) return false;
    return sel.type === 'node' && sel.nodeKeys.has(props.key);
  };

  const clickImageHandler = () => {
    const currentEditor = editor();
    if (currentEditor === undefined) return;
    if (!currentEditor.isEditable()) return;
    if (isSelectedAsNode()) return;
    currentEditor.update(() => {
      const sel = $createNodeSelection();
      sel.add(props.key);
      $setSelection(sel);
    });
  };

  const deleteImage = () => {
    const currentEditor = editor();
    if (currentEditor === undefined) return;
    removeNodeAndRestoreSelection(currentEditor, props.key, $isImageNode);
  };

  const viewFull = () => {
    if (state() === 'ok') {
      setViewerOpen(true);
    }
  };

  const loadImage = () => {
    setState('ok');
    setImageDims([imageRef.naturalWidth, imageRef.naturalHeight]);
    editor()?.dispatchCommand(UPDATE_MEDIA_SIZE_COMMAND, [
      props.key,
      {
        width: imageRef.naturalWidth,
        height: imageRef.naturalHeight,
      },
      'image',
    ]);
  };

  const onImageError = () => {
    if (shownUrl()) {
      // only set error if we looked for a real url
      setState('error');
    }
  };

  let cleanupListners = () => {};

  onMount(() => {
    imageRef.addEventListener('load', loadImage);
    imageRef.addEventListener('error', onImageError);
    const e = editor();
    if (e) {
      cleanupListners = mergeRegister(
        e.registerCommand(
          UPLOAD_MEDIA_START_COMMAND,
          ([key]) => {
            if (key !== props.key) return false;
            setUploading(true);
            return true;
          },
          COMMAND_PRIORITY_LOW
        ),
        e.registerCommand(
          UPLOAD_MEDIA_SUCCESS_COMMAND,
          ([key]) => {
            if (key !== props.key) return false;
            setUploading(false);
            return true;
          },
          COMMAND_PRIORITY_LOW
        ),
        e.registerCommand(
          UPLOAD_MEDIA_FAILURE_COMMAND,
          ([key]) => {
            if (key !== props.key) return false;
            setUploading(false);
            toast.failure('Failed to upload image');
            return true;
          },
          COMMAND_PRIORITY_LOW
        )
      );

      setTimeout(() => {
        e.dispatchCommand(ON_MEDIA_COMPONENT_MOUNT_COMMAND, [
          props.key,
          'image',
        ]);
      }, 10);
    }
  });

  onCleanup(() => {
    imageRef.removeEventListener('load', loadImage);
    imageRef.removeEventListener('error', onImageError);
    cleanupListners();
  });

  const persistScale = debounce((value: number) => {
    const currentEditor = editor();
    if (!interactable() || !currentEditor?.isEditable()) return;
    currentEditor.update(() => {
      if (!currentEditor.isEditable()) return;
      const node = $getNodeByKey(props.key);
      if (node && $isImageNode(node)) node.setScale(value, false);
    });
  }, 60);
  // Only a resize saves the scale. Saving on mount would write in every
  // editor showing the picture, including one that lost focus to another
  // split, and that write moves focus back into the document.
  createEffect(on(scale, persistScale, { defer: true }));
  createEffect(() => {
    if (!interactable()) {
      persistScale.clear();
      const committedScale = editor()?.read(() => {
        const node = $getNodeByKey(props.key);
        return node && $isImageNode(node) ? node.getScale() : props.scale;
      });
      setScale(committedScale ?? props.scale);
    }
  });

  const debouncedSetHover = debounce((state: boolean) => {
    setImageHover(state);
  }, 300);

  // A block fills the width up to its own; an inline image takes its own
  // width, which a table sized to its content needs, and the line caps it.
  const boxSize = () => {
    const width = effectiveDims()[0];
    if (props.inline) {
      const shown = width * scale();
      return {
        width: width
          ? `${props.maxWidth ? Math.min(shown, props.maxWidth) : shown}px`
          : undefined,
        'max-width': '100%',
      };
    }
    return {
      width: width ? '100%' : undefined,
      'max-width': `${width ? width * scale() : 640}px`,
    };
  };

  const image = () => (
    <Dialog open={viewerOpen()} onOpenChange={setViewerOpen}>
      <DialogClosesOnNavigation />
      <div
        ref={containerRef}
        class={cn(
          'relative max-w-full place-items-center',
          props.inline ? 'inline-grid align-middle' : 'my-4 grid',
          props.openOnClick &&
            !props.linked &&
            state() === 'ok' &&
            'cursor-zoom-in',
          isSelectedAsNode() && 'ring-3 ring-edge-muted',
          state() === 'error' && 'pattern-edge-muted pattern-diagonal-8',
          state() === 'error' && !effectiveDims()[0] && 'min-h-44',
          // If there are no constrained dimensions, center the image
          !props.inline &&
            !props.constrainedWidth &&
            !props.constrainedHeight &&
            'mx-auto',
          // Under a list item, sit at the item's text like Notion
          !props.inline && 'in-[li]:mx-0 in-[li]:my-2'
        )}
        style={{
          ...boxSize(),
          'aspect-ratio':
            effectiveDims()[0] && effectiveDims()[1]
              ? `${effectiveDims()[0] / effectiveDims()[1]}`
              : 'auto',
        }}
        onClick={(e: MouseEvent) => {
          // The enclosing link handles the click.
          if (props.linked) return;
          e.preventDefault();
          if (props.openOnClick) {
            viewFull();
            return;
          }
          clickImageHandler();
        }}
        onDblClick={(e: MouseEvent) => {
          if (props.linked) return;
          e.preventDefault();
          viewFull();
        }}
        onMouseEnter={() => {
          debouncedSetHover(true);
        }}
        onMouseLeave={() => {
          debouncedSetHover.clear();
          setImageHover(false);
        }}
      >
        <Show when={state() === 'ok' && interactable()}>
          <ResizeHandle
            scale={scale}
            setScale={(value) => {
              if (interactable() && editor()?.isEditable()) setScale(value);
            }}
            side="left"
            imageDims={effectiveDims}
            containerRef={containerRef}
          />
          <ResizeHandle
            scale={scale}
            setScale={(value) => {
              if (interactable() && editor()?.isEditable()) setScale(value);
            }}
            side="right"
            imageDims={effectiveDims}
            containerRef={containerRef}
          />
        </Show>
        <img
          crossorigin={crossOrigin()}
          class={cn(
            'h-full object-contain',
            effectiveDims()[0] > 0 && 'absolute inset-0 size-full',
            (state() === 'loading' || state() === 'error') && 'invisible',
            state() === 'loading' &&
              !effectiveDims()[0] &&
              'absolute inset-0 size-0'
          )}
          draggable={true}
          use:internalDrag={true}
          onDragStart={(e) => {
            // Dropped in this editor the image moves; anywhere else it is
            // copied from its URL.
            if (interactable() && editor()?.isEditable())
              e.dataTransfer?.setData(DRAG_DATA_FORMAT, props.key);
            // A native app shows a blob URL that dies with this image; carry
            // the image's own URL out instead.
            if (shownUrl().startsWith('blob:') && props.srcType === 'url') {
              e.dataTransfer?.setData('text/uri-list', props.url);
              e.dataTransfer?.setData('text/plain', props.url);
            }
          }}
          ref={imageRef}
          // Uploaded pictures have no alt text, and an empty alt would mark
          // them decorative, hidden from screen readers.
          alt={props.alt || undefined}
          src={shownUrl()}
          style={{
            width: effectiveDims()[0] ? '100%' : 'auto',
          }}
        />

        <Show when={state() === 'error'}>
          <div class="absolute top-0 left-0 size-full flex flex-col justify-center items-center gap-2 text-ink-extra-muted">
            <ImageIcon class="size-5" />
            <div>{ImageErrors[imageError() ?? 'FALLBACK']}</div>
          </div>
        </Show>

        <Show when={state() === 'loading'}>
          <Show
            when={effectiveDims()[0] > 0}
            fallback={
              <MediaLoadingPlaceholder kind="image" label={props.alt} />
            }
          >
            <Skeleton.Root
              label={t('documentLoading.image')}
              class="absolute top-0 left-0 size-full"
            >
              <Skeleton.Box class="size-full" />
            </Skeleton.Root>
          </Show>
        </Show>

        <Show when={uploading() && state() !== 'error'}>
          <div class="absolute flex gap-2 top-2 left-2 justify-center items-center p-2">
            <Spinner size="sm" decorative />
            Saving Image...
          </div>
        </Show>

        <Show
          when={
            !props.linked &&
            (isSelectedAsNode() || imageHover()) &&
            (state() === 'ok' || state() === 'error')
          }
        >
          <Layer depth={3}>
            <div class="size-full absolute top-0 left-0 pointer-events-none bg-edge/10" />
            <MediaButtons
              delete={interactable() ? deleteImage : undefined}
              enlarge={state() === 'ok' ? viewFull : undefined}
              newTab={
                state() === 'ok'
                  ? () => {
                      window.open(imageUrl(), '_blank');
                    }
                  : undefined
              }
              containerRef={containerRef}
            />
          </Layer>
        </Show>
      </div>

      <Dialog.Portal>
        <Dialog.Overlay class="fixed inset-0 z-modal scrim-glass" />
        <Lightbox
          src={shownUrl}
          crossOrigin={crossOrigin()}
          getBlob={sourceCredentialed() ? fetchSourceBlob : undefined}
          imageId={() => props.id}
          navigationHidden
        />
      </Dialog.Portal>
    </Dialog>
  );

  return (
    <Show
      when={!(props.errorFallback && state() === 'error')}
      fallback={props.errorFallback?.()}
    >
      {image()}
    </Show>
  );
}
