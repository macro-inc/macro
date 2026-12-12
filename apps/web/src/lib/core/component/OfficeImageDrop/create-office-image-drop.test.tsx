import type { EntityDragData } from '@entity';
import { cleanup, render } from '@solidjs/testing-library';
import {
  createDraggable,
  DragDropProvider,
  useDragDropContext,
} from '@thisbeyond/solid-dnd';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import {
  createOfficeImageDrop,
  type OfficeImageDropHandle,
  type OfficeImageDropPoint,
} from './create-office-image-drop';

const PNG_BYTES = new Uint8Array([
  0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00,
]);

afterEach(() => {
  cleanup();
});

function createDragEvent(
  type: 'dragenter' | 'dragover' | 'dragleave' | 'drop',
  init: {
    types?: string[];
    files?: File[];
    items?: Array<{
      kind: string;
      type: string;
      getAsFile?: () => File | null;
      webkitGetAsEntry?: () => null;
    }>;
    clientX?: number;
    clientY?: number;
  } = {}
): { event: DragEvent; dataTransfer: { dropEffect: string } } {
  const files = init.files ?? [];
  const items =
    init.items ??
    files.map((file) => ({
      kind: 'file',
      type: file.type,
      getAsFile: () => file,
      webkitGetAsEntry: () => null,
    }));
  const dataTransfer = {
    dropEffect: 'none',
    types: init.types ?? (files.length > 0 ? ['Files'] : []),
    items,
    files,
    getData: () => '',
  };
  const event = new Event(type, { bubbles: true, cancelable: true });
  Object.defineProperties(event, {
    dataTransfer: { value: dataTransfer },
    clientX: { value: init.clientX ?? 120 },
    clientY: { value: init.clientY ?? 80 },
  });
  return { event: event as DragEvent, dataTransfer };
}

async function flushMicrotasks() {
  for (let i = 0; i < 6; i++) {
    await Promise.resolve();
  }
}

describe('createOfficeImageDrop', () => {
  it('inserts OS-dropped image files, prevents browser navigation, and clears hover state', async () => {
    const inserted: Array<{ files: File[]; point?: OfficeImageDropPoint }> = [];
    const errors: string[] = [];
    let handle!: OfficeImageDropHandle;
    let surface!: HTMLDivElement;

    render(() => {
      handle = createOfficeImageDrop({
        canEdit: () => true,
        onInsertImages: (files, point) => {
          inserted.push({ files, point });
        },
        onError: (msg) => errors.push(msg),
      });
      return (
        <div ref={handle.guardRef}>
          <div
            ref={(el) => {
              surface = el;
              handle.ref(el);
            }}
          />
        </div>
      );
    });

    const png = new File([PNG_BYTES], 'slide-pic.png', { type: 'image/png' });
    const enter = createDragEvent('dragenter', { files: [png] });
    surface.dispatchEvent(enter.event);
    expect(enter.event.defaultPrevented).toBe(true);
    expect(enter.dataTransfer.dropEffect).toBe('copy');
    expect(handle.isDraggingOver()).toBe(true);

    const drop = createDragEvent('drop', {
      files: [png],
      clientX: 240,
      clientY: 160,
    });
    surface.dispatchEvent(drop.event);
    await flushMicrotasks();

    expect(drop.event.defaultPrevented).toBe(true);
    expect(handle.isDraggingOver()).toBe(false);
    expect(errors).toEqual([]);
    expect(inserted).toHaveLength(1);
    expect(inserted[0].files.map((f) => f.name)).toEqual(['slide-pic.png']);
    expect(inserted[0].point).toEqual({ clientX: 240, clientY: 160 });
  });

  it('prevents tab navigation on read-only file drops without showing overlay or mutating', async () => {
    const inserted: File[][] = [];
    const errors: string[] = [];
    let handle!: OfficeImageDropHandle;
    let surface!: HTMLDivElement;

    render(() => {
      handle = createOfficeImageDrop({
        canEdit: () => false,
        onInsertImages: (files) => {
          inserted.push(files);
        },
        onError: (msg) => errors.push(msg),
      });
      return (
        <div
          ref={(el) => {
            surface = el;
            handle.ref(el);
          }}
        />
      );
    });

    const png = new File([PNG_BYTES], 'readonly.png', { type: 'image/png' });
    const over = createDragEvent('dragover', { files: [png] });
    surface.dispatchEvent(over.event);
    expect(over.event.defaultPrevented).toBe(true);
    expect(over.dataTransfer.dropEffect).toBe('none');
    expect(handle.isDraggingOver()).toBe(false);

    const drop = createDragEvent('drop', { files: [png] });
    surface.dispatchEvent(drop.event);
    await flushMicrotasks();

    expect(drop.event.defaultPrevented).toBe(true);
    expect(inserted).toEqual([]);
    expect(errors).toEqual([]);
  });

  it('blocks tab navigation for non-image file drops without mutating', async () => {
    const inserted: File[][] = [];
    const errors: string[] = [];
    let handle!: OfficeImageDropHandle;
    let surface!: HTMLDivElement;

    render(() => {
      handle = createOfficeImageDrop({
        canEdit: () => true,
        onInsertImages: (files) => {
          inserted.push(files);
        },
        onError: (msg) => errors.push(msg),
      });
      return (
        <div
          ref={(el) => {
            surface = el;
            handle.ref(el);
          }}
        />
      );
    });

    const pdf = new File(['%PDF'], 'contract.pdf', { type: 'application/pdf' });
    const over = createDragEvent('dragover', { files: [pdf] });
    surface.dispatchEvent(over.event);
    expect(over.event.defaultPrevented).toBe(true);
    expect(over.dataTransfer.dropEffect).toBe('none');
    expect(handle.isDraggingOver()).toBe(false);

    const drop = createDragEvent('drop', { files: [pdf] });
    surface.dispatchEvent(drop.event);
    await flushMicrotasks();

    expect(drop.event.defaultPrevented).toBe(true);
    expect(inserted).toEqual([]);
    expect(errors).toEqual(['Only image files can be dropped here.']);
  });

  it('preserves internal slide-rail text/plain drags while blocking OS file navigation on outer chrome', () => {
    let handle!: OfficeImageDropHandle;
    let outer!: HTMLDivElement;
    let railItem!: HTMLDivElement;
    let railDropped = false;

    render(() => {
      handle = createOfficeImageDrop({
        canEdit: () => true,
        onInsertImages: () => {},
      });
      return (
        <div
          ref={(el) => {
            outer = el;
            handle.guardRef(el);
          }}
        >
          <div
            ref={(el) => {
              railItem = el;
            }}
            onDrop={() => {
              railDropped = true;
            }}
          />
          <div ref={handle.ref} />
        </div>
      );
    });

    // Slide-rail drag carries only text/plain: guardRef must NOT preventDefault.
    const railOver = createDragEvent('dragover', {
      types: ['text/plain'],
      items: [{ kind: 'string', type: 'text/plain' }],
    });
    railItem.dispatchEvent(railOver.event);
    expect(railOver.event.defaultPrevented).toBe(false);

    const railDrop = createDragEvent('drop', {
      types: ['text/plain'],
      items: [{ kind: 'string', type: 'text/plain' }],
    });
    railItem.dispatchEvent(railDrop.event);
    expect(railDropped).toBe(true);
    expect(railDrop.event.defaultPrevented).toBe(false);

    // Dropping an OS file onto outer chrome (ribbon/rail) MUST preventDefault.
    const png = new File([PNG_BYTES], 'accidental.png', { type: 'image/png' });
    const chromeDrop = createDragEvent('drop', { files: [png] });
    outer.dispatchEvent(chromeDrop.event);
    expect(chromeDrop.event.defaultPrevented).toBe(true);
  });

  it('inserts in-app Macro Drive image documents via solid-dnd and ignores non-image entities', async () => {
    let context!: NonNullable<ReturnType<typeof useDragDropContext>>;
    let handle!: OfficeImageDropHandle;
    const [canEdit, setCanEdit] = createSignal(true);
    const inserted: File[][] = [];

    const imageEntity: EntityDragData = {
      type: 'document',
      id: 'drive-img-1',
      name: 'Diagram',
      ownerId: 'owner-1',
      fileType: 'png',
      dragType: 'entity',
      operation: () => 'move',
    };

    const markdownEntity: EntityDragData = {
      type: 'document',
      id: 'drive-md-1',
      name: 'Notes',
      ownerId: 'owner-1',
      fileType: 'md',
      dragType: 'entity',
      operation: () => 'move',
    };

    function Harness() {
      context = useDragDropContext()!;
      const imgSource = createDraggable('img-source', imageEntity);
      const mdSource = createDraggable('md-source', markdownEntity);
      handle = createOfficeImageDrop({
        canEdit,
        onInsertImages: (files) => {
          inserted.push(files);
        },
        fetchEntityBlob: async (id) =>
          id === 'drive-img-1'
            ? new Blob([PNG_BYTES], { type: 'image/png' })
            : undefined,
      });
      return (
        <>
          <div ref={imgSource.ref} />
          <div ref={mdSource.ref} />
          <div ref={handle.ref} />
        </>
      );
    }

    render(() => (
      <DragDropProvider
        collisionDetector={(_source, targets) => {
          const target = targets[0];
          const disabled = target?.data.isDropTargetDisabled;
          if (typeof disabled === 'function' && disabled()) return null;
          return target ?? null;
        }}
      >
        <Harness />
      </DragDropProvider>
    ));

    // Non-image entity drag must NOT activate the Office image droppable.
    context[1].dragStart('md-source');
    expect(handle.isDraggingOver()).toBe(false);
    context[1].dragEnd();
    await flushMicrotasks();
    expect(inserted).toEqual([]);

    // Read-only mode must NOT activate the Office image droppable.
    setCanEdit(false);
    context[1].dragStart('img-source');
    expect(handle.isDraggingOver()).toBe(false);
    context[1].dragEnd();
    await flushMicrotasks();
    expect(inserted).toEqual([]);

    // Editable mode + image entity activates and inserts fetched image.
    setCanEdit(true);
    context[1].dragStart('img-source');
    expect(handle.isDraggingOver()).toBe(true);
    context[1].dragEnd();
    await flushMicrotasks();
    expect(handle.isDraggingOver()).toBe(false);
    expect(inserted).toHaveLength(1);
    expect(inserted[0][0].name).toBe('Diagram.png');
    expect(inserted[0][0].type).toBe('image/png');
  });

  it('clears drag-over feedback on dragover-only leave, read-only toggle, and ignored nested subtrees', () => {
    let handle!: OfficeImageDropHandle;
    let surface!: HTMLDivElement;
    let margin!: HTMLDivElement;
    const [canEdit, setCanEdit] = createSignal(true);

    render(() => {
      handle = createOfficeImageDrop({
        canEdit,
        ignoreTarget: (target) =>
          target instanceof Element && Boolean(target.closest('[data-margin]')),
        onInsertImages: () => {},
      });
      return (
        <div
          ref={(el) => {
            surface = el;
            handle.ref(el);
          }}
        >
          <div
            data-margin=""
            ref={(el) => {
              margin = el;
            }}
          />
        </div>
      );
    });

    const png = new File([PNG_BYTES], 'chart.png', { type: 'image/png' });

    // Even if dragover activates hover without a prior dragenter, dragleave clears it.
    surface.dispatchEvent(createDragEvent('dragover', { files: [png] }).event);
    expect(handle.isDraggingOver()).toBe(true);
    surface.dispatchEvent(createDragEvent('dragleave', { files: [png] }).event);
    expect(handle.isDraggingOver()).toBe(false);

    // Turning read-only mid-drag immediately clears hover feedback.
    surface.dispatchEvent(createDragEvent('dragenter', { files: [png] }).event);
    expect(handle.isDraggingOver()).toBe(true);
    setCanEdit(false);
    expect(handle.isDraggingOver()).toBe(false);

    // Ignored nested subtrees (such as Word comment margins) do not get hijacked.
    setCanEdit(true);
    const marginDrop = createDragEvent('drop', { files: [png] });
    margin.dispatchEvent(marginDrop.event);
    expect(marginDrop.event.defaultPrevented).toBe(false);
  });
});
