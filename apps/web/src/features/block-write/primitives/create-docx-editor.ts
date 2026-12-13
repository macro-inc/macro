import * as engine from '@core/docx-engine/client';
import type {
  EditOp,
  EditResult,
  FindOptions,
  OpcAssetDescriptor,
  PageInfo,
  Pos,
  Selection,
  StyleInfo,
} from '@core/docx-engine/types';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  fetchOfficeAssetBlob,
  uploadOfficeAsset,
} from '@queries/storage/office-runtime';
import type { LoroDoc, LoroEventBatch } from 'loro-crdt';
import { createSignal, onCleanup } from 'solid-js';
import { DocxCollab } from '../core/docx-collab';
import { configureDocxText, readCollabState } from '../core/docx-loro';
import { createPageRenderer } from './create-page-renderer';

let instances = 0;

/** Points to CSS pixels at 100% zoom. */
export const PX_PER_PT = 96 / 72;

export type DocxEditorOptions = {
  /** Collaborative document, or null for a standalone raw `.docx`. */
  doc: LoroDoc | null;
  /** Document ID for private `office_assets` fetch/upload. */
  documentId?: string;
  /** Standalone raw `.docx` bytes when there is no shared document. */
  original?: Uint8Array;
  /** Whether this user may change the document. */
  editable: boolean;
  /** The name this person's tracked changes are recorded under. */
  author?: string;
  /** Called with this user's selection when it changes. */
  onSelection?: (selection: Selection | undefined) => void;
  onError?: (error: unknown) => void;
};

/**
 * One open document: the engine session in the worker, its link to the
 * shared document, the page renderer, and the editing state the view shows.
 */
export function createDocxEditor(options: DocxEditorOptions) {
  const docKey = `docx-${++instances}-${Math.random().toString(36).slice(2)}`;
  const [pages, setPages] = createSignal<PageInfo[]>([]);
  const [state, setState] = createSignal<EditResult>();
  const [ready, setReady] = createSignal(false);
  /** Bumps whenever the document's content changes. */
  const [revision, setRevision] = createSignal(0);
  const [zoom, setZoom] = createSignal(1);
  const [styles, setStyles] = createSignal<StyleInfo[]>([]);
  const [markup, setMarkupSignal] = createSignal(true);
  const assetAbort = new AbortController();
  const assetCache = new Map<string, Promise<Uint8Array>>();
  let collab: DocxCollab | undefined;
  let stopEarlyBuffer: (() => void) | undefined;
  let disposed = false;

  const renderer = createPageRenderer({
    docKey,
    scale: () => zoom() * PX_PER_PT,
    onError: options.onError,
  });

  function take(result: EditResult | null | undefined) {
    if (!result || disposed) return;
    setState(result);
    if (result.pages) {
      setPages(result.pages);
      renderer.update(result.pages, result.bands ?? []);
    }
    if (result.changed || result.pages) setRevision((r) => r + 1);
    options.onSelection?.(result.selection);
  }

  function fetchAsset(desc: OpcAssetDescriptor): Promise<Uint8Array> {
    const cached = assetCache.get(desc.sha256);
    if (cached) return cached;
    if (!options.documentId) {
      return Promise.reject(
        new Error('Cannot fetch office asset without documentId.')
      );
    }
    const documentId = options.documentId;
    const pending = fetchOfficeAssetBlob(documentId, desc.blob_ref, {
      contentType: desc.content_type,
      signal: assetAbort.signal,
    })
      .then((blob) => blob.arrayBuffer())
      .then((buffer) => new Uint8Array(buffer))
      .catch((error: unknown) => {
        assetCache.delete(desc.sha256);
        throw error;
      });
    assetCache.set(desc.sha256, pending);
    return pending;
  }

  async function uploadAsset(
    bytes: Uint8Array,
    contentType: string
  ): Promise<OpcAssetDescriptor> {
    if (!options.documentId) {
      throw new Error('Cannot upload office asset without documentId.');
    }
    const uploaded = await uploadOfficeAsset(
      options.documentId,
      bytes,
      contentType,
      { signal: assetAbort.signal }
    );
    assetCache.set(uploaded.sha256, Promise.resolve(bytes));
    return {
      blob_ref: uploaded.blobRef,
      sha256: uploaded.sha256,
      content_type: uploaded.contentType,
      byte_len: uploaded.byteLen,
    };
  }

  /**
   * Opens the shared v3 document and hydrates its offloaded `opcAssets`.
   * Subscribes before reading state so remote edits/assets arriving during
   * async asset fetches are buffered and replayed once the engine is ready.
   */
  async function openShared(doc: LoroDoc) {
    configureDocxText(doc);
    const buffered: LoroEventBatch[] = [];
    const unsubscribeEarly = doc.subscribe((batch) => {
      buffered.push(batch);
    });
    stopEarlyBuffer = unsubscribeEarly;

    const collabState = readCollabState(doc);
    const hydrated: Record<string, Uint8Array> = {};
    const entries = Object.entries(collabState.assets ?? {});
    if (entries.length > 0) {
      const settled = await Promise.allSettled(
        entries.map(async ([partPath, desc]) => ({
          partPath,
          bytes: await fetchAsset(desc),
        }))
      );
      for (const result of settled) {
        if (result.status === 'fulfilled') {
          hydrated[result.value.partPath] = result.value.bytes;
        } else if (!disposed) {
          options.onError?.(result.reason);
        }
      }
    }
    if (disposed) {
      unsubscribeEarly();
      stopEarlyBuffer = undefined;
      return { opened: undefined, buffered: [] as LoroEventBatch[] };
    }
    const opened = await engine.openCollabDocumentWithAssets(
      docKey,
      collabState,
      Math.floor(Math.random() * 2 ** 48),
      hydrated
    );
    return { opened, buffered };
  }

  /** Keeps the engine in step with the shared document from now on. */
  function follow(doc: LoroDoc, buffered: readonly LoroEventBatch[] = []) {
    stopEarlyBuffer?.();
    stopEarlyBuffer = undefined;
    collab = new DocxCollab(doc, adapter, {
      undo: options.editable,
      selection: () => state()?.selection,
      uploadAsset: options.documentId ? uploadAsset : undefined,
      fetchAsset: options.documentId ? fetchAsset : undefined,
      onRemote: (result, restored) => {
        take(result);
        if (restored)
          run([
            {
              op: 'select',
              anchor: restored.anchor,
              focus: restored.focus,
            },
          ]);
      },
      onError: options.onError,
    });
    if (buffered.length > 0) {
      collab.replayBufferedEvents(buffered);
    }
  }

  function show(opened: { pages: PageInfo[]; state: EditResult }) {
    setPages(opened.pages);
    renderer.update(opened.pages);
    take(opened.state);
  }

  async function open() {
    const doc = options.doc;
    let opened: { pages: PageInfo[]; state: EditResult } | undefined;
    let buffered: LoroEventBatch[] = [];
    if (doc) {
      const shared = await openShared(doc);
      opened = shared.opened;
      buffered = shared.buffered;
    } else {
      opened = await engine.openDocument(
        docKey,
        (options.original ?? new Uint8Array()).slice().buffer
      );
    }
    if (disposed || !opened) return;
    if (options.author) await engine.setAuthor(docKey, options.author);
    if (doc) {
      if (options.editable) await engine.setExternalUndo(docKey, true);
      follow(doc, buffered);
    }
    show(opened);
    setStyles(await engine.styles(docKey));
    setReady(true);
  }

  const adapter = {
    apply: (ops: EditOp[], group?: string) =>
      engine.applyOps(docKey, ops, group),
    applyRemote: (changes: Parameters<typeof engine.applyRemote>[1]) =>
      engine.applyRemote(docKey, changes),
    putAsset: (partPath: string, bytes: Uint8Array) =>
      engine.putAsset(docKey, partPath, bytes),
    deleteAsset: (partPath: string) => engine.deleteAsset(docKey, partPath),
  };

  // Operations queue up while one is in flight; queued typing merges.
  type Queued = { ops: EditOp[]; group?: string };
  const queue: Queued[] = [];
  let pumping = false;

  function coalesce(): Queued | undefined {
    const first = queue.shift();
    if (!first) return undefined;
    const typing = (q: Queued) =>
      q.group === 'typing' &&
      q.ops.length === 1 &&
      q.ops[0].op === 'insertText';
    if (!typing(first)) return first;
    let text = (first.ops[0] as { text: string }).text;
    while (queue.length && typing(queue[0])) {
      text += (queue.shift()!.ops[0] as { text: string }).text;
    }
    return { ops: [{ op: 'insertText', text }], group: 'typing' };
  }

  async function pump() {
    if (pumping) return;
    pumping = true;
    try {
      for (let next = coalesce(); next; next = coalesce()) {
        if (disposed) return;
        try {
          const result = collab
            ? await collab.apply(next.ops, next.group)
            : await engine.applyOps(docKey, next.ops, next.group);
          take(result);
        } catch (error) {
          options.onError?.(error);
        }
      }
    } finally {
      pumping = false;
    }
  }

  /** Runs operations after any already queued. */
  function run(ops: EditOp[], group?: string) {
    if (!ready() && ops.some((op) => op.op !== 'select')) return;
    const editing = ops.some(
      (op) =>
        ![
          'select',
          'move',
          'selectAll',
          'selectWord',
          'selectParagraph',
        ].includes(op.op)
    );
    if (editing && !options.editable) return;
    queue.push({ ops, group });
    fireAndForget(pump(), 'docx-editor');
  }

  async function undo() {
    if (collab) {
      collab.undo();
      return;
    }
    try {
      take(await engine.undo(docKey));
    } catch (error) {
      options.onError?.(error);
    }
  }

  async function redo() {
    if (collab) {
      collab.redo();
      return;
    }
    try {
      take(await engine.redo(docKey));
    } catch (error) {
      options.onError?.(error);
    }
  }

  async function setMarkup(next: boolean) {
    setMarkupSignal(next);
    take(await engine.setMarkup(docKey, next));
  }

  open().catch((error: unknown) => options.onError?.(error));

  onCleanup(() => {
    disposed = true;
    stopEarlyBuffer?.();
    stopEarlyBuffer = undefined;
    assetAbort.abort();
    assetCache.clear();
    collab?.dispose();
    renderer.dispose();
    void engine.closeDocument(docKey).catch(() => {});
  });

  return {
    docKey,
    ready,
    pages,
    state,
    revision,
    styles,
    zoom,
    setZoom(next: number) {
      if (Math.abs(next - zoom()) < 0.001) return;
      setZoom(next);
      renderer.invalidate();
    },
    markup,
    setMarkup,
    renderer,
    run,
    undo,
    redo,
    canUndo: () => (collab ? collab.canUndo() : !!state()?.format.canUndo),
    canRedo: () => (collab ? collab.canRedo() : !!state()?.format.canRedo),
    hitTest: (page: number, x: number, y: number) =>
      engine.hitTest(docKey, page, x, y),
    caretAt: (pos: Pos) => engine.caretAt(docKey, pos),
    rangeRects: (from: Pos, to: Pos) => engine.rangeRects(docKey, from, to),
    paragraphs: () => engine.paragraphs(docKey),
    /** The comments stored in the document (Word's). */
    documentComments: () => engine.documentComments(docKey),
    selectedText: () => engine.selectedText(docKey),
    /** The matches of a search in the body, with their highlights. */
    find: (query: string, findOptions: FindOptions) =>
      engine.find(docKey, query, findOptions),
    /** The selection for the clipboard (paragraphs, HTML and text). */
    copySelection: () => engine.copySelection(docKey),
    save: () => engine.saveDocument(docKey),
    /** Waits until queued operations and remote changes are applied. */
    async idle() {
      while (pumping || queue.length)
        await new Promise((r) => setTimeout(r, 5));
      await collab?.idle();
    },
  };
}

export type DocxEditor = ReturnType<typeof createDocxEditor>;
