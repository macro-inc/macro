import { t } from '@app/lib/i18n';
import { DialogClosesOnNavigation } from '@components/app/mobile/close-on-navigation';
import { internalDrag } from '@core/directive/internalDragState';

false && internalDrag;

import { URL_PARAMS } from '@block-md/constants';
import { useMaybeMarkdownDocument } from '@block-md/context/markdown-document-context';
import { copyLink } from '@block-md/util/copyLink';
import { Lightbox } from '@core/component/Lightbox';
import { ScopedPortal } from '@core/component/ScopedPortal';
import { toast } from '@core/component/Toast/Toast';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { copyImageToClipboard, downloadImage } from '@core/util/imageActions';
import { displayImageUrl, isImageProxyUrl } from '@core/util/imageProxy';
import { createNativeImageSrc } from '@core/util/nativeImageSrc';
import { platformFetch } from '@core/util/platformFetch';
import { buildSimpleEntityUrl, openExternalUrl } from '@core/util/url';
import ImageIcon from '@icon/system/regular/image-broken.svg';
import { Dialog } from '@kobalte/core/dialog';
import { mergeRegister } from '@lexical/utils';
import {
  $getId,
  $isImageNode,
  BACKGROUND_UPDATE_TAGS,
  type ImageCrop,
  type ImageDecoratorProps,
  type ImageNode,
} from '@macro-inc/lexical-core';
import { calculateEffectiveDimensions } from '@macro-inc/lexical-core/utils/media';
import { debounce } from '@solid-primitives/scheduled';
import { cn, Skeleton, Spinner } from '@ui';
import {
  $createNodeSelection,
  $getNodeByKey,
  $getSelection,
  $isNodeSelection,
  $isRangeSelection,
  $setSelection,
  COMMAND_PRIORITY_HIGH,
  COMMAND_PRIORITY_LOW,
  KEY_SPACE_COMMAND,
  KEY_TAB_COMMAND,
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
import { match } from 'ts-pattern';
import {
  isWrapperWithIds,
  LexicalWrapperContext,
} from '../../context/LexicalWrapperContext';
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
import { ImageCommentCount } from './ImageCommentCount';
import { ImageCropOverlay } from './ImageCropOverlay';
import { ImageResizeGrips } from './ImageResizeGrips';
import { ImageToolbar, type ImageToolbarActions } from './ImageToolbar';
import {
  croppedImageStyle,
  FULL_CROP,
  imagePlacement,
  LIST_ITEM_IMAGE_MAX_WIDTH,
  presetScale,
  settledCrop,
} from './imageLayout';
import { MediaLoadingPlaceholder } from './MediaLoadingPlaceholder';

type ImageState = 'loading' | 'ok' | 'error';

type ImageError = 'UNAUTHORIZED' | 'MISSING' | 'GONE' | 'FALLBACK';

const imageErrorMessage = (error: ImageError) =>
  match(error)
    .with('UNAUTHORIZED', () => t('markdownImage.errorUnauthorized'))
    .with('MISSING', () => t('markdownImage.errorMissing'))
    .with('GONE', () => t('markdownImage.errorGone'))
    .with('FALLBACK', () => t('markdownImage.errorFallback'))
    .exhaustive();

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
  let clipRef!: HTMLDivElement;
  let toolbarRef: HTMLDivElement | undefined;

  const lexicalWrapper = useContext(LexicalWrapperContext);
  const editor = () => lexicalWrapper?.editor;
  const interactable = () => lexicalWrapper?.isInteractable() ?? false;
  // Lexical's editability isn't reactive; the listener below keeps this in step.
  const [editable, setEditable] = createSignal(editor()?.isEditable() ?? false);
  const canEdit = () => interactable() && editable();
  // The opened document, which both the document view and the legacy block
  // provide.
  const markdownDocument = useMaybeMarkdownDocument();

  const [viewerOpen, setViewerOpen] = createSignal(false);
  const [imageHover, setImageHover] = createSignal(false);
  // Focus on the image or its toolbar, the keyboard's way to the read-only
  // toolbar.
  const [focused, setFocused] = createSignal(false);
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
  const [anchor, setAnchor] = createSignal<HTMLDivElement>();
  const [inListItem, setInListItem] = createSignal(false);
  // Whether this image is the editor's own node, rather than one in a
  // rendered excerpt (a mention preview) that inherits the editor's context.
  const [editorNode, setEditorNode] = createSignal(false);
  // How the editor's selection holds this image: picked on its own, or inside
  // a text selection. Read from the editor state, so it holds while blurred.
  const [selectedAs, setSelectedAs] = createSignal<'none' | 'node' | 'range'>(
    'none'
  );
  const [resizing, setResizing] = createSignal(false);
  const [popupOpen, setPopupOpen] = createSignal(false);
  // The toolbar hides on a click elsewhere, even when that click (outside the
  // editor) leaves the image selected.
  const [dismissed, setDismissed] = createSignal(false);
  // The crop being drawn, while in crop mode.
  const [cropDraft, setCropDraft] = createSignal<ImageCrop>();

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

  const crop = () => props.crop ?? FULL_CROP;
  const placement = () =>
    imagePlacement({
      align: props.align,
      constrained: !!(props.constrainedWidth || props.constrainedHeight),
      inListItem: inListItem(),
    });
  // Crop mode shows the whole picture; otherwise only the cropped part.
  const visibleCrop = () => (cropDraft() ? FULL_CROP : crop());
  const visibleWidth = () => effectiveDims()[0] * visibleCrop().width;
  const visibleHeight = () => effectiveDims()[1] * visibleCrop().height;
  const croppedWidth = () => effectiveDims()[0] * crop().width;
  const maxWidth = () => {
    if (!visibleWidth()) return 640;
    const width = visibleWidth() * scale();
    // A list item image starts at a modest width; resizing sets its own.
    if (inListItem() && scale() === 1)
      return Math.min(width, LIST_ITEM_IMAGE_MAX_WIDTH);
    return width;
  };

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

  const isSelectedAsNode = () => selectedAs() === 'node';
  const $selectedAs = () => {
    const sel = $getSelection();
    if ($isNodeSelection(sel)) return sel.has(props.key) ? 'node' : 'none';
    if (!$isRangeSelection(sel) || sel.isCollapsed()) return 'none';
    return $getNodeByKey(props.key)?.isSelected(sel) ? 'range' : 'none';
  };

  // A new selection brings back a toolbar a click elsewhere hid.
  createEffect(on(isSelectedAsNode, () => setDismissed(false)));

  const clickImageHandler = () => {
    setDismissed(false);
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

  /** Runs `write` on this image node in one editor update. */
  const updateImage = (write: (node: ImageNode) => void) => {
    const currentEditor = editor();
    if (!currentEditor || !canEdit()) return;
    currentEditor.update(() => {
      const node = $getNodeByKey(props.key);
      if (node && $isImageNode(node)) write(node);
    });
  };

  const deleteImage = () => {
    const currentEditor = editor();
    if (currentEditor === undefined) return;
    removeNodeAndRestoreSelection(currentEditor, props.key, $isImageNode);
  };

  // Closing the viewer returns focus to the image when the keyboard opened it.
  let refocusFrame = false;
  const viewFull = () => {
    if (state() === 'ok') {
      refocusFrame = document.activeElement === clipRef;
      setViewerOpen(true);
    }
  };
  const onViewerOpenChange = (open: boolean) => {
    setViewerOpen(open);
    if (open || !refocusFrame) return;
    refocusFrame = false;
    queueMicrotask(() => clipRef.focus({ preventScroll: true }));
  };

  const focusEditor = () =>
    editor()?.getRootElement()?.focus({ preventScroll: true });
  // Escape from the toolbar returns to where the keyboard entered it.
  const leaveToolbar = () => {
    if (canEdit()) focusEditor();
    else clipRef.focus({ preventScroll: true });
  };
  const focusToolbar = () => {
    const button = toolbarRef?.querySelector<HTMLElement>(
      'button:not([disabled])'
    );
    button?.focus();
    return !!button;
  };

  onMount(() => {
    const within = (target: EventTarget | null) =>
      target instanceof Node &&
      (containerRef.contains(target) || !!toolbarRef?.contains(target));
    const onFocusIn = (e: FocusEvent) => setFocused(within(e.target));
    // Focus leaving for nothing focusable sends no focusin.
    const onFocusOut = (e: FocusEvent) => {
      if (!e.relatedTarget) setFocused(false);
    };
    document.addEventListener('focusin', onFocusIn);
    document.addEventListener('focusout', onFocusOut);
    onCleanup(() => {
      document.removeEventListener('focusin', onFocusIn);
      document.removeEventListener('focusout', onFocusOut);
    });
  });

  // Without edit rights the image takes focus itself: Tab moves into its
  // toolbar (Comment, View larger) and Enter or Space opens it larger.
  const onFrameKeyDown = (e: KeyboardEvent) => {
    if (canEdit() || props.linked || e.target !== clipRef) return;
    if (e.key === 'Tab' && !e.shiftKey) {
      if (focusToolbar()) e.preventDefault();
    } else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      viewFull();
    }
  };

  const applyCrop = () => {
    const draft = cropDraft();
    if (!draft) return;
    updateImage((node) => node.setCrop(settledCrop(draft)));
    setCropDraft(undefined);
    focusEditor();
  };
  const cancelCrop = () => {
    setCropDraft(undefined);
    focusEditor();
  };

  const getBlob = async () => {
    const response = await platformFetch(shownUrl(), {
      credentials:
        crossOrigin() === 'use-credentials' ? 'include' : 'same-origin',
    });
    return response.blob();
  };

  // A node of the opened document's own editor: only that editor keeps node
  // ids the document resolves. A version in history, a comment, a channel or
  // an excerpt has none.
  const inDocumentEditor = () =>
    markdownDocument !== undefined &&
    isWrapperWithIds(lexicalWrapper) &&
    editorNode();

  const linkedDocument = () => {
    if (!markdownDocument || !inDocumentEditor()) return;
    const kind = markdownDocument.kind();
    return {
      // Tasks, snippets and skills open on their own routes.
      type: kind === 'document' ? 'md' : kind,
      id: markdownDocument.documentId(),
    };
  };

  // Read when copying, so the link carries the node's id as it is then.
  const nodeLink = (target: { type: string; id: string }) => {
    const nodeId = editor()?.read(() => {
      const node = $getNodeByKey(props.key);
      return node ? $getId(node) : null;
    });
    if (!nodeId) return undefined;
    return buildSimpleEntityUrl(target, { [URL_PARAMS.nodeId]: nodeId });
  };

  // The decorator's mount is `display: contents`, so the column is the first
  // ancestor with a box: the list item or the editor root.
  const columnWidth = () => {
    let box = containerRef.parentElement;
    while (box && box.clientWidth === 0) box = box.parentElement;
    if (!box) return effectiveDims()[0];
    const style = getComputedStyle(box);
    return (
      box.clientWidth -
      Number.parseFloat(style.paddingLeft) -
      Number.parseFloat(style.paddingRight)
    );
  };

  const toolbarActions = (): ImageToolbarActions => {
    const loaded = state() === 'ok';
    const editable = canEdit();
    const linked = linkedDocument();
    return {
      align:
        editable && !inListItem()
          ? (value) => updateImage((node) => node.setAlign(value))
          : undefined,
      startCrop: editable && loaded ? () => setCropDraft(crop()) : undefined,
      applyCrop,
      cancelCrop,
      resetCrop:
        editable && props.crop
          ? () => updateImage((node) => node.setCrop(undefined))
          : undefined,
      viewLarger: loaded ? viewFull : undefined,
      copyImage: loaded
        ? () => copyImageToClipboard(getBlob, imageUrl())
        : undefined,
      download: loaded
        ? () => downloadImage(getBlob, props.id || 'image')
        : undefined,
      copyLink: linked
        ? async () => {
            const link = nodeLink(linked);
            if (!link) return false;
            return (await copyLink(link)).isOk();
          }
        : undefined,
      openOriginal: loaded ? () => openExternalUrl(imageUrl()) : undefined,
      setSize:
        editable && loaded
          ? (fraction) => {
              const value = presetScale({
                columnWidth: columnWidth(),
                croppedWidth: croppedWidth(),
                fraction,
              });
              if (value !== undefined) setScale(value);
            }
          : undefined,
      saveAlt: editable
        ? (alt) =>
            updateImage((node) => node.setAlt(alt.replace(/\s*\n\s*/g, ' ')))
        : undefined,
      delete: editable ? deleteImage : undefined,
    };
  };

  const showToolbar = () => {
    // Inside a link a click follows the link, so the image adds no actions.
    if (props.linked) return false;
    if (state() === 'loading' || resizing()) return false;
    if (cropDraft()) return true;
    // A click elsewhere closes the toolbar and any menu or field it opened.
    if (canEdit() && dismissed()) return false;
    if (popupOpen()) return true;
    if (canEdit()) return isSelectedAsNode();
    return (imageHover() || focused()) && state() === 'ok';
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
    setInListItem(!!containerRef.closest('li'));
    setEditorNode(
      !!editor()?.getElementByKey(props.key)?.contains(containerRef)
    );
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
            toast.failure(t('markdownImage.uploadFailed'));
            return true;
          },
          COMMAND_PRIORITY_LOW
        ),
        // Tab from the selected image moves into its toolbar.
        e.registerCommand(
          KEY_TAB_COMMAND,
          (event) => {
            if (event.shiftKey || !$isOnlyThisNodeSelected()) return false;
            if (!focusToolbar()) return false;
            event.preventDefault();
            return true;
          },
          COMMAND_PRIORITY_HIGH
        ),
        // Space on the selected image opens it larger.
        e.registerCommand(
          KEY_SPACE_COMMAND,
          (event) => {
            if (state() !== 'ok' || !$isOnlyThisNodeSelected()) return false;
            event.preventDefault();
            viewFull();
            return true;
          },
          COMMAND_PRIORITY_HIGH
        ),
        // Lexical calls what the listener returns as its cleanup.
        e.registerEditableListener((value) => {
          setEditable(value);
          // A crop drawn before the document turned read-only can't be saved.
          if (!value) setCropDraft(undefined);
        }),
        e.registerUpdateListener(({ editorState }) => {
          setSelectedAs(editorState.read($selectedAs));
          // Lexical can move the image's DOM into or out of a list.
          setInListItem(!!containerRef.closest('li'));
        })
      );
      setSelectedAs(e.getEditorState().read($selectedAs));
      setEditable(e.isEditable());

      setTimeout(() => {
        e.dispatchCommand(ON_MEDIA_COMPONENT_MOUNT_COMMAND, [
          props.key,
          'image',
        ]);
      }, 10);
    }
  });

  const $isOnlyThisNodeSelected = () => {
    const sel = $getSelection();
    return (
      $isNodeSelection(sel) && sel.getNodes().length === 1 && sel.has(props.key)
    );
  };

  onCleanup(() => {
    imageRef.removeEventListener('load', loadImage);
    imageRef.removeEventListener('error', onImageError);
    cleanupListners();
  });

  // A click outside the image and its toolbar hides the toolbar.
  createEffect(() => {
    if (!showToolbar() || cropDraft()) return;
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target;
      if (!(target instanceof Element)) return;
      if (containerRef.contains(target) || toolbarRef?.contains(target)) return;
      if (target.closest('[role="menu"], [data-image-alt]')) return;
      // The toolbar unmounts with its menu or field open, so they never
      // report closing.
      setPopupOpen(false);
      setDismissed(true);
    };
    document.addEventListener('pointerdown', onPointerDown, true);
    onCleanup(() =>
      document.removeEventListener('pointerdown', onPointerDown, true)
    );
  });

  // In crop mode Enter applies and Escape cancels while focus is on the image
  // or its toolbar, not in another pane or dialog.
  createEffect(() => {
    if (!cropDraft()) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Enter' && e.key !== 'Escape') return;
      const target = e.target;
      if (
        !(target instanceof Node) ||
        !(containerRef.contains(target) || toolbarRef?.contains(target))
      )
        return;
      // Enter on a toolbar button (Cancel, Done) is that button's.
      if (e.key === 'Enter' && toolbarRef?.contains(target)) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.key === 'Enter') applyCrop();
      else cancelCrop();
    };
    window.addEventListener('keydown', onKeyDown, true);
    onCleanup(() => window.removeEventListener('keydown', onKeyDown, true));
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

  const showHover = debounce(() => setImageHover(true), 300);
  const hideHover = debounce(() => setImageHover(false), 200);
  const setHover = (hover: boolean) => {
    showHover.clear();
    hideHover.clear();
    if (hover) showHover();
    else hideHover();
  };

  // A block fills the width up to its own; an inline image takes its own
  // width, which a table sized to its content needs, and the line caps it.
  const boxSize = () => {
    if (props.inline) {
      const shown = visibleWidth() * scale();
      return {
        width: visibleWidth()
          ? `${props.maxWidth ? Math.min(shown, props.maxWidth) : shown}px`
          : undefined,
        'max-width': '100%',
      };
    }
    return {
      width: visibleWidth() ? '100%' : undefined,
      'max-width': `${maxWidth()}px`,
    };
  };
  // Without edit rights the image takes focus itself, unless a link holds it.
  const framesFocus = () => !canEdit() && !props.linked && state() === 'ok';

  const image = () => (
    <Dialog open={viewerOpen()} onOpenChange={onViewerOpenChange}>
      <DialogClosesOnNavigation />
      <div
        ref={containerRef}
        // Editor shells that swallow clicks let this one through.
        data-lexical-interactive
        class={cn(
          'relative max-w-full',
          props.inline
            ? 'inline-grid align-middle'
            : [
                // Even space above and below. The toolbar floats over the
                // line above while the image is selected, as the text
                // toolbar does over the line above a selection.
                'my-4 in-[li]:my-2',
                match(placement())
                  .with('left', () => 'mr-auto')
                  .with('center', () => 'mx-auto')
                  .with('right', () => 'ml-auto')
                  .exhaustive(),
              ]
        )}
        style={boxSize()}
        onMouseEnter={() => setHover(true)}
        onMouseLeave={() => setHover(false)}
      >
        {/* Holds the toolbar at the top of the screen while the image's own
        top is scrolled away. One pixel tall (taking no space): the toolbar
        hides while its anchor is clipped, and a zero-height anchor on a
        clipping edge counts as clipped. */}
        <div ref={setAnchor} class="sticky top-0 -mb-px h-px w-full" />
        {/* The picture's own box: the grips and the comment count sit on its
        corners. */}
        <div class="relative">
          <div
            ref={clipRef}
            data-image-frame
            tabindex={framesFocus() ? 0 : undefined}
            role={framesFocus() ? 'group' : undefined}
            aria-label={
              framesFocus()
                ? props.alt || t('markdownImage.toolbarLabel')
                : undefined
            }
            on:keydown={onFrameKeyDown}
            class={cn(
              'relative grid w-full place-items-center overflow-hidden rounded-[8px]',
              'hover:outline-1 hover:outline-offset-2 hover:outline-edge-focus',
              'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent',
              isSelectedAsNode() &&
                'outline-2 outline-offset-2 outline-accent hover:outline-2 hover:outline-accent',
              props.openOnClick &&
                !props.linked &&
                state() === 'ok' &&
                'cursor-zoom-in',
              state() === 'error' &&
                'pattern-edge-muted pattern-diagonal-8 ring-1 ring-inset ring-edge-muted',
              state() === 'error' && !effectiveDims()[0] && 'min-h-44'
            )}
            style={{
              'aspect-ratio':
                visibleWidth() && visibleHeight()
                  ? `${visibleWidth() / visibleHeight()}`
                  : 'auto',
            }}
            onClick={(e: MouseEvent) => {
              // The enclosing link handles the click.
              if (props.linked) return;
              e.preventDefault();
              if (cropDraft()) return;
              if (props.openOnClick) {
                viewFull();
                return;
              }
              clickImageHandler();
            }}
            onDblClick={(e: MouseEvent) => {
              if (props.linked) return;
              e.preventDefault();
              if (cropDraft()) return;
              viewFull();
            }}
          >
            <img
              crossorigin={crossOrigin()}
              // Uploaded pictures have no alt text, and an empty alt would mark
              // them decorative, hidden from screen readers.
              alt={props.alt || undefined}
              class={cn(
                'h-full object-contain',
                effectiveDims()[0] > 0 && 'absolute inset-0 size-full',
                effectiveDims()[0] > 0 &&
                  props.crop &&
                  !cropDraft() &&
                  'max-w-none',
                (state() === 'loading' || state() === 'error') && 'invisible',
                state() === 'loading' &&
                  !effectiveDims()[0] &&
                  'absolute inset-0 size-0'
              )}
              draggable={!cropDraft()}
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
              src={shownUrl()}
              style={
                effectiveDims()[0] > 0 && props.crop && !cropDraft()
                  ? croppedImageStyle(props.crop)
                  : { width: effectiveDims()[0] ? '100%' : 'auto' }
              }
            />

            <Show when={selectedAs() === 'range'}>
              <div class="pointer-events-none absolute inset-0 bg-accent/20" />
            </Show>

            <Show when={cropDraft()}>
              {(draft) => (
                <ImageCropOverlay crop={draft()} onChange={setCropDraft} />
              )}
            </Show>

            <Show when={state() === 'error'}>
              {/* A small frame shows only the icon; the message stays its name. */}
              <div
                role="img"
                aria-label={imageErrorMessage(imageError() ?? 'FALLBACK')}
                class="@container-size absolute top-0 left-0 size-full"
              >
                <div class="flex size-full flex-col items-center justify-center gap-2 p-4 text-center text-sm text-ink-muted [@container(max-height:5rem)]:p-0">
                  <ImageIcon class="size-5 shrink-0 text-ink-extra-muted" />
                  <div
                    aria-hidden="true"
                    class="@max-[10rem]:hidden [@container(max-height:8rem)]:hidden"
                  >
                    {imageErrorMessage(imageError() ?? 'FALLBACK')}
                  </div>
                </div>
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
              <div class="menu-surface absolute top-2 left-2 flex items-center gap-1.5 px-2 py-1 text-xs text-ink-muted">
                <Spinner size="sm" decorative />
                {t('markdownImage.uploading')}
              </div>
            </Show>
          </div>

          <Show
            when={
              canEdit() &&
              isSelectedAsNode() &&
              state() === 'ok' &&
              !cropDraft() &&
              !isMobile()
            }
          >
            <ImageResizeGrips
              box={clipRef}
              placement={placement()}
              croppedWidth={croppedWidth()}
              columnWidth={columnWidth}
              onScale={setScale}
              onResizingChange={setResizing}
            />
          </Show>
          <div class="absolute top-2 right-2 z-1">
            <ImageCommentCount nodeKey={props.key} canEdit={canEdit()} />
          </div>
        </div>
      </div>

      {/* Outside the editable text, like the selection toolbar; touch
      toolbars escape the split to sit above mobile chrome. */}
      <ScopedPortal scope={isTouchDevice() ? 'global' : 'local'}>
        <Show when={showToolbar() && anchor()}>
          {(toolbarAnchor) => (
            <ImageToolbar
              ref={(element) => {
                toolbarRef = element;
              }}
              anchor={toolbarAnchor()}
              column={editor()?.getRootElement() ?? undefined}
              nodeKey={props.key}
              canEdit={canEdit()}
              placement={placement()}
              cropping={!!cropDraft()}
              alt={props.alt}
              actions={toolbarActions()}
              onEscape={leaveToolbar}
              onPopupOpenChange={setPopupOpen}
              onHoverChange={setHover}
            />
          )}
        </Show>
      </ScopedPortal>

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
