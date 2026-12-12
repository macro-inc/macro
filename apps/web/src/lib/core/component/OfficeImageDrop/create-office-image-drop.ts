import { internalDragExceedsThreshold } from '@core/directive/internalDragState';
import { extractFileSystemEntries } from '@core/util/dataTransfer';
import { fireAndForget } from '@core/util/fireAndForget';
import { isEntityDragEvent } from '@entity';
import { fetchBinaryDocumentBlob } from '@queries/storage/binary-document';
import { createDroppable, useDragDropContext } from '@thisbeyond/solid-dnd';
import {
  type Accessor,
  createEffect,
  createSignal,
  createUniqueId,
  onCleanup,
} from 'solid-js';
import { fetchSafeImageAsFile } from './office-image-clipboard';
import {
  classifyDataTransferDrag,
  extractDraggedImageEntities,
  extractSafeImageUrlFromHtml,
  filterImageFiles,
  hasDraggedFiles,
} from './office-image-drop-core';

export type OfficeImageDropPoint = {
  clientX: number;
  clientY: number;
};

export type CreateOfficeImageDropOptions = {
  /** Whether the open document may be edited. */
  canEdit: Accessor<boolean>;
  /** Extra gate (e.g., editor loaded and stage active). Defaults to true. */
  enabled?: Accessor<boolean>;
  /** Inserts one or more dropped image files at the optional pointer position. */
  onInsertImages: (
    files: File[],
    point?: OfficeImageDropPoint
  ) => Promise<void> | void;
  /** Non-fatal error feedback (unsupported drop or failed fetch). */
  onError?: (message: string) => void;
  /** Optional predicate to skip native drops inside nested drop zones (e.g. comments). */
  ignoreTarget?: (target: EventTarget | null) => boolean;
  /** Optional active target scope (e.g. sheet or slide ID); aborts drop if it changes mid-fetch. */
  scopeKey?: Accessor<string | number | undefined>;
  /** Override for loading in-app Macro Drive image documents (for tests). */
  fetchEntityBlob?: (documentId: string) => Promise<Blob | undefined>;
};

export type OfficeImageDropHandle = {
  /** Attach to the active editing surface (canvas/grid/pages). */
  ref: (element: HTMLElement) => void;
  /**
   * Attach to an outer editor wrapper (ribbon/rail/margins) to block browser
   * tab navigation on OS file drops without interfering with non-file internal
   * drags (such as slide-rail or selection-pane reordering).
   */
  guardRef: (element: HTMLElement) => void;
  /** True while an insertable image (OS or Macro Drive) hovers over `ref`. */
  isDraggingOver: Accessor<boolean>;
};

function readFileEntry(entry: FileSystemFileEntry): Promise<File | undefined> {
  return new Promise((resolve) => {
    entry.file(
      (file) => resolve(file),
      () => resolve(undefined)
    );
  });
}

async function fetchHtmlDraggedImage(html: string): Promise<File | undefined> {
  const src = extractSafeImageUrlFromHtml(html);
  if (!src) return undefined;
  return fetchSafeImageAsFile(src, 'image');
}

/**
 * Shared image drag-and-drop bridge for Office editors (Slides, Spreadsheet,
 * Word). Handles both external OS/browser image drops (preventing default
 * browser tab navigation even in read-only mode) and in-app Macro Drive entity
 * drags via `ItemDndProvider`.
 */
export function createOfficeImageDrop(
  options: CreateOfficeImageDropOptions
): OfficeImageDropHandle {
  const isActive = () => options.canEdit() && (options.enabled?.() ?? true);
  const fetchBlob = options.fetchEntityBlob ?? fetchBinaryDocumentBlob;
  const [nativeOver, setNativeOver] = createSignal(false);
  let dragCounter = 0;
  const clearHover = () => {
    dragCounter = 0;
    setNativeOver(false);
  };
  let disposed = false;
  let targetCleanup: (() => void) | undefined;
  let guardCleanup: (() => void) | undefined;

  createEffect(() => {
    if (!isActive()) clearHover();
  });

  onCleanup(() => {
    disposed = true;
    clearHover();
    targetCleanup?.();
    guardCleanup?.();
  });

  // ---- In-app Macro Drive entity drag-and-drop (solid-dnd) ----------------
  const dndContext = useDragDropContext();
  const droppableId = `office-image-drop-${createUniqueId()}`;

  let droppable: ReturnType<typeof createDroppable> | undefined;
  let acceptsEntityDrag: () => boolean = () => false;

  if (dndContext) {
    const [dragState, { onDragEnd }] = dndContext;
    acceptsEntityDrag = () =>
      isActive() &&
      extractDraggedImageEntities(dragState.active.draggable?.data).length > 0;
    droppable = createDroppable(droppableId, {
      isDropTargetDisabled: () => !acceptsEntityDrag(),
    });

    onDragEnd((event) => {
      if (event.droppable?.id !== droppableId || !isActive()) return;
      if (!isEntityDragEvent(event)) return;
      const entities = extractDraggedImageEntities(event.draggable.data);
      if (entities.length === 0) return;

      const coords = dragState.active.sensor?.coordinates.current;
      const point = coords
        ? { clientX: coords.x, clientY: coords.y }
        : undefined;
      const capturedScope = options.scopeKey?.();

      fireAndForget(
        (async () => {
          const settled = await Promise.allSettled(
            entities.map(async (entity) => {
              const blob = await fetchBlob(entity.id);
              if (!blob) throw new Error('Could not load image');
              const filename = entity.name.includes('.')
                ? entity.name
                : `${entity.name}.${entity.fileType || 'png'}`;
              return new File([blob], filename, {
                type: blob.type || `image/${entity.fileType || 'png'}`,
              });
            })
          );
          if (
            disposed ||
            !isActive() ||
            (options.scopeKey && options.scopeKey() !== capturedScope)
          ) {
            return;
          }
          const files = settled.flatMap((result) =>
            result.status === 'fulfilled' ? [result.value] : []
          );
          if (files.length === 0) {
            options.onError?.('That picture could not be inserted.');
            return;
          }
          await options.onInsertImages(files, point);
        })(),
        'office-image-drop'
      );
    });
  }

  // ---- Native HTML5 file & browser image drag-and-drop --------------------
  function attachTarget(element: HTMLElement) {
    const handleDragEnter = (e: DragEvent) => {
      if (options.ignoreTarget?.(e.target)) {
        clearHover();
        return;
      }
      const kind = classifyDataTransferDrag(
        e.dataTransfer,
        internalDragExceedsThreshold()
      );
      if (kind === 'ignored') return;

      // Always prevent default browser file navigation on file drags, even
      // when read-only or when non-image files are dragged.
      if (kind === 'image' || kind === 'non-image-file') {
        e.preventDefault();
        e.stopPropagation();
      } else if (isActive()) {
        e.preventDefault();
        e.stopPropagation();
      } else {
        return;
      }

      if (!isActive() || kind === 'non-image-file') {
        if (e.dataTransfer) e.dataTransfer.dropEffect = 'none';
        clearHover();
        return;
      }

      dragCounter++;
      if (e.dataTransfer) e.dataTransfer.dropEffect = 'copy';
      setNativeOver(true);
    };

    const handleDragOver = (e: DragEvent) => {
      if (options.ignoreTarget?.(e.target)) {
        clearHover();
        return;
      }
      const kind = classifyDataTransferDrag(
        e.dataTransfer,
        internalDragExceedsThreshold()
      );
      if (kind === 'ignored') return;

      if (kind === 'image' || kind === 'non-image-file') {
        e.preventDefault();
        e.stopPropagation();
      } else if (isActive()) {
        e.preventDefault();
        e.stopPropagation();
      } else {
        return;
      }

      if (!isActive() || kind === 'non-image-file') {
        if (e.dataTransfer) e.dataTransfer.dropEffect = 'none';
        clearHover();
        return;
      }

      if (e.dataTransfer) e.dataTransfer.dropEffect = 'copy';
      if (dragCounter === 0) dragCounter = 1;
      if (!nativeOver()) setNativeOver(true);
    };

    const handleDragLeave = (e: DragEvent) => {
      if (options.ignoreTarget?.(e.target)) return;
      const related = e.relatedTarget;
      const leftSurface =
        !related || !(related instanceof Node) || !element.contains(related);
      if (leftSurface) {
        clearHover();
      } else if (dragCounter > 0) {
        dragCounter = Math.max(0, dragCounter - 1);
        if (dragCounter === 0) setNativeOver(false);
      }
      const kind = classifyDataTransferDrag(
        e.dataTransfer,
        internalDragExceedsThreshold()
      );
      if (kind === 'ignored') return;
      if (kind === 'image' || kind === 'non-image-file' || isActive()) {
        e.stopPropagation();
      }
    };

    const handleDrop = (e: DragEvent) => {
      if (options.ignoreTarget?.(e.target)) {
        clearHover();
        return;
      }
      const kind = classifyDataTransferDrag(
        e.dataTransfer,
        internalDragExceedsThreshold()
      );
      clearHover();
      if (kind === 'ignored') return;

      const isFileDrag = kind === 'image' || kind === 'non-image-file';
      if (isFileDrag) {
        e.preventDefault();
        e.stopPropagation();
      } else if (isActive()) {
        e.preventDefault();
        e.stopPropagation();
      } else {
        return;
      }

      if (!isActive() || !e.dataTransfer) return;

      const point: OfficeImageDropPoint = {
        clientX: e.clientX,
        clientY: e.clientY,
      };
      const capturedScope = options.scopeKey?.();
      const dt = e.dataTransfer;
      const html = kind === 'external-html' ? dt.getData('text/html') : '';
      const { fileEntries, directoryEntries } = extractFileSystemEntries(dt);
      const fallbackFiles = dt.files ? Array.from(dt.files) : [];

      fireAndForget(
        (async () => {
          let files: File[] = [];
          if (fileEntries.length > 0) {
            const resolved = await Promise.all(fileEntries.map(readFileEntry));
            files = resolved.filter((f): f is File => f !== undefined);
          } else if (
            fallbackFiles.length > 0 &&
            directoryEntries.length === 0
          ) {
            files = fallbackFiles;
          } else if (html) {
            const fetched = await fetchHtmlDraggedImage(html);
            if (fetched) files = [fetched];
          }

          if (
            disposed ||
            !isActive() ||
            (options.scopeKey && options.scopeKey() !== capturedScope)
          ) {
            return;
          }

          if (files.length === 0) {
            if (directoryEntries.length > 0 || kind === 'non-image-file') {
              options.onError?.('Only image files can be dropped here.');
            } else if (kind === 'external-html') {
              options.onError?.('That picture could not be loaded.');
            }
            return;
          }

          const { images, skippedCount } = filterImageFiles(files);
          if (images.length === 0) {
            if (skippedCount > 0) {
              options.onError?.('Only image files can be dropped here.');
            }
            return;
          }

          await options.onInsertImages(images, point);
        })(),
        'office-image-drop'
      );
    };

    element.addEventListener('dragenter', handleDragEnter);
    element.addEventListener('dragover', handleDragOver);
    element.addEventListener('dragleave', handleDragLeave);
    element.addEventListener('drop', handleDrop);
    window.addEventListener('dragend', clearHover);
    window.addEventListener('drop', clearHover);
    window.addEventListener('blur', clearHover);

    return () => {
      element.removeEventListener('dragenter', handleDragEnter);
      element.removeEventListener('dragover', handleDragOver);
      element.removeEventListener('dragleave', handleDragLeave);
      element.removeEventListener('drop', handleDrop);
      window.removeEventListener('dragend', clearHover);
      window.removeEventListener('drop', clearHover);
      window.removeEventListener('blur', clearHover);
    };
  }

  /** Prevents browser tab navigation if an OS file drops on outer chrome. */
  function attachGuard(element: HTMLElement) {
    const blockFileNav = (e: DragEvent) => {
      if (!hasDraggedFiles(e.dataTransfer)) return;
      e.preventDefault();
      if (e.dataTransfer) e.dataTransfer.dropEffect = 'none';
    };
    element.addEventListener('dragover', blockFileNav);
    element.addEventListener('drop', blockFileNav);
    return () => {
      element.removeEventListener('dragover', blockFileNav);
      element.removeEventListener('drop', blockFileNav);
    };
  }

  return {
    ref(element: HTMLElement) {
      targetCleanup?.();
      droppable?.ref(element);
      targetCleanup = attachTarget(element);
    },
    guardRef(element: HTMLElement) {
      guardCleanup?.();
      guardCleanup = attachGuard(element);
    },
    isDraggingOver: () =>
      isActive() &&
      (nativeOver() ||
        Boolean(droppable?.isActiveDroppable && acceptsEntityDrag())),
  };
}
