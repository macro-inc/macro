import type {
  Change,
  DeltaOp,
  EditOp,
  EditResult,
  OpcAssetDescriptor,
  RemoteChange,
  Selection,
} from '@core/docx-engine/types';
import { TextDrift } from '@macro-inc/collaboration/office/text-drift';
import { type LoroDoc, type LoroEventBatch, UndoManager } from 'loro-crdt';
import {
  collectTouched,
  configureDocxText,
  DOCX_LORO_CONTAINERS,
  DOCX_ORIGINS,
  emptyTouched,
  parseOpcAssetDescriptor,
  remoteChanges,
  type Touched,
  writeChanges,
} from './docx-loro';

/** Typing within this many milliseconds is one undo step. */
const MERGE_INTERVAL = 800;

const BASE64_PREFIX = 'b64:';

const EXTENSION_MIME_TYPES: Record<string, string> = {
  png: 'image/png',
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  gif: 'image/gif',
  webp: 'image/webp',
  bmp: 'image/bmp',
  avif: 'image/avif',
  ico: 'image/x-icon',
  svg: 'image/svg+xml',
  emf: 'image/x-emf',
  wmf: 'image/x-wmf',
  tif: 'image/tiff',
  tiff: 'image/tiff',
};

function decodeBase64(encoded: string): Uint8Array {
  const binary = atob(encoded);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

function sniffMimeFromBytes(bytes: Uint8Array): string | undefined {
  if (
    bytes.byteLength >= 4 &&
    bytes[0] === 0x89 &&
    bytes[1] === 0x50 &&
    bytes[2] === 0x4e &&
    bytes[3] === 0x47
  )
    return 'image/png';
  if (
    bytes.byteLength >= 3 &&
    bytes[0] === 0xff &&
    bytes[1] === 0xd8 &&
    bytes[2] === 0xff
  )
    return 'image/jpeg';
  if (
    bytes.byteLength >= 4 &&
    bytes[0] === 0x47 &&
    bytes[1] === 0x49 &&
    bytes[2] === 0x46 &&
    bytes[3] === 0x38
  )
    return 'image/gif';
  if (
    bytes.byteLength >= 12 &&
    bytes[0] === 0x52 &&
    bytes[1] === 0x49 &&
    bytes[2] === 0x46 &&
    bytes[3] === 0x46 &&
    bytes[8] === 0x57 &&
    bytes[9] === 0x45 &&
    bytes[10] === 0x42 &&
    bytes[11] === 0x50
  )
    return 'image/webp';
  if (bytes.byteLength >= 2 && bytes[0] === 0x42 && bytes[1] === 0x4d)
    return 'image/bmp';
  return undefined;
}

function resolveBinaryPartContentType(
  doc: LoroDoc,
  changes: readonly Change[],
  partPath: string,
  bytes: Uint8Array
): string {
  const normalized = partPath.startsWith('/') ? partPath : `/${partPath}`;
  const dot = normalized.lastIndexOf('.');
  const ext = dot >= 0 ? normalized.slice(dot + 1).toLowerCase() : '';
  const overrideKey = `override|${normalized}`;
  const defaultKey = ext ? `default|${ext}` : '';

  let defaultFromChanges: string | undefined;
  for (const change of changes) {
    if (
      change.t !== 'entry' ||
      change.container !== DOCX_LORO_CONTAINERS.types ||
      typeof change.value !== 'string' ||
      !change.value
    ) {
      continue;
    }
    if (change.key === overrideKey) return change.value;
    if (defaultKey && change.key === defaultKey) {
      defaultFromChanges = change.value;
    }
  }
  const typesMap = doc.getMap(DOCX_LORO_CONTAINERS.types);
  const overrideType = typesMap.get(overrideKey);
  if (typeof overrideType === 'string' && overrideType) return overrideType;
  if (defaultFromChanges) return defaultFromChanges;
  if (defaultKey) {
    const extType = typesMap.get(defaultKey);
    if (typeof extType === 'string' && extType) return extType;
  }
  return (
    sniffMimeFromBytes(bytes) ??
    (ext ? EXTENSION_MIME_TYPES[ext] : undefined) ??
    'application/octet-stream'
  );
}

/** The engine as the collaboration bridge drives it. */
export interface DocxEngine {
  apply(ops: EditOp[], group?: string): Promise<EditResult | null>;
  applyRemote(changes: RemoteChange[]): Promise<EditResult | null>;
  putAsset?(partPath: string, bytes: Uint8Array): Promise<void>;
  deleteAsset?(partPath: string): Promise<void>;
}

export type DocxCollabOptions = {
  /**
   * Whether this peer keeps an undo history of its own edits (default true;
   * viewers only follow along).
   */
  undo?: boolean;
  /** The selection to store with an undo step. */
  selection?: () => Selection | undefined;
  /** Called with the engine's result after changes from elsewhere applied. */
  onRemote?: (result: EditResult, restored?: Selection) => void;
  /** Called when an engine call fails. */
  onError?: (error: unknown) => void;
  /**
   * Uploads newly inserted binary OPC parts (e.g. dropped/pasted images) to
   * private document-scoped storage so `opcAssets` stores descriptors instead
   * of base64 in Loro.
   */
  uploadAsset?: (
    bytes: Uint8Array,
    contentType: string
  ) => Promise<OpcAssetDescriptor>;
  /** Fetches remote `opcAssets` binary bytes into the local WASM engine. */
  fetchAsset?: (descriptor: OpcAssetDescriptor) => Promise<Uint8Array>;
};

function merge(into: Touched, from: Touched) {
  for (const id of from.blocks) into.blocks.add(id);
  for (const entry of from.entries) into.entries.add(entry);
  for (const asset of from.assets) into.assets.add(asset);
}

function hasPending(touched: Touched): boolean {
  return (
    touched.blocks.size > 0 ||
    touched.entries.size > 0 ||
    touched.assets.size > 0
  );
}

function isSelection(value: unknown): value is Selection {
  return (
    typeof value === 'object' &&
    value !== null &&
    'anchor' in value &&
    'focus' in value
  );
}

/**
 * Keeps one engine session and one collaborative Loro document in step.
 *
 * Local edits run in the engine first; their changes (text deltas, block
 * fields, new and removed blocks) are written to the Loro document in one
 * commit. Changes from other peers, and from undo and redo of the shared
 * history, are read from Loro events and handed to the engine as whole
 * blocks. Calls are serialized, so the engine never computes an edit
 * against a document that changed under it, except for remote changes that
 * arrive while an edit is in flight: those are recorded, the edit's text
 * deltas are transformed past them, and the affected blocks are sent to the
 * engine again so both sides converge.
 */
export class DocxCollab {
  private chain: Promise<unknown> = Promise.resolve();
  /** Remote changes the engine has not seen yet. */
  private pending: Touched = emptyTouched();
  /** Paragraph text changes the engine's copy hasn't caught up with. */
  private readonly drift = new TextDrift();
  private flushing = false;
  private restored: Selection | undefined;
  private readonly undoManager: UndoManager | undefined;
  /** The group of the last local edit (typing merges into one step). */
  private lastGroup: string | undefined;
  private readonly unsubscribe: () => void;

  constructor(
    private readonly doc: LoroDoc,
    private readonly engine: DocxEngine,
    private readonly options: DocxCollabOptions = {}
  ) {
    configureDocxText(doc);
    this.unsubscribe = doc.subscribe((batch) => this.onEvents(batch));
    if (options.undo === false) return;
    this.undoManager = new UndoManager(doc, {
      mergeInterval: MERGE_INTERVAL,
      maxUndoSteps: 300,
      excludeOriginPrefixes: [DOCX_ORIGINS.comment],
      onPush: () => ({
        value: (options.selection?.() ?? null) as never,
        cursors: [],
      }),
      onPop: (_isUndo, meta) => {
        const value = meta?.value as unknown;
        this.restored = isSelection(value) ? value : undefined;
      },
    });
  }

  /** Stops listening; the Loro document and engine stay as they are. */
  dispose() {
    this.unsubscribe();
    this.undoManager?.free();
  }

  /**
   * Replays Loro event batches buffered before `DocxCollab` subscribed (for
   * example during async initial `opcAssets` hydration on open) so no remote
   * edits or asset updates are lost.
   */
  replayBufferedEvents(batches: readonly LoroEventBatch[]) {
    for (const batch of batches) this.onEvents(batch);
  }

  private serial<T>(run: () => Promise<T>): Promise<T> {
    const next = this.chain.then(run, run);
    this.chain = next.catch(() => {});
    return next;
  }

  /**
   * Resynchronizes the local WASM engine back to Loro's authoritative state
   * when an async `uploadAsset` fails after `engine.apply` already mutated
   * local session memory.
   */
  private async rollbackEngineChanges(changes: readonly Change[]) {
    const rollbackTouched = emptyTouched();
    const rollbackAssets = new Set<string>();
    for (const change of changes) {
      switch (change.t) {
        case 'block':
          rollbackTouched.blocks.add(change.block.id);
          break;
        case 'fields':
        case 'text':
        case 'remove':
          rollbackTouched.blocks.add(change.id);
          break;
        case 'entry':
          if (
            change.container === DOCX_LORO_CONTAINERS.parts &&
            typeof change.value === 'string' &&
            change.value.startsWith(BASE64_PREFIX)
          ) {
            rollbackAssets.add(change.key);
          } else if (change.container === DOCX_LORO_CONTAINERS.assets) {
            rollbackAssets.add(change.key);
          } else {
            rollbackTouched.entries.add(
              `${change.container}\u0000${change.key}`
            );
          }
          break;
      }
    }

    const assetsMap = this.doc.getMap(DOCX_LORO_CONTAINERS.assets);
    for (const partPath of rollbackAssets) {
      const raw = assetsMap.get(partPath);
      if (raw === undefined || raw === null) {
        try {
          await this.engine.deleteAsset?.(partPath);
        } catch (err) {
          this.options.onError?.(err);
        }
      } else {
        const descriptor = parseOpcAssetDescriptor(raw);
        if (descriptor && this.options.fetchAsset && this.engine.putAsset) {
          try {
            const bytes = await this.options.fetchAsset(descriptor);
            await this.engine.putAsset(partPath, bytes);
          } catch (err) {
            this.options.onError?.(err);
          }
        }
      }
    }

    const revert = remoteChanges(this.doc, rollbackTouched);
    if (revert.length || rollbackAssets.size > 0) {
      const result = await this.engine.applyRemote(revert);
      if (result) this.options.onRemote?.(result);
    }
  }

  private onEvents(batch: LoroEventBatch) {
    if (batch.origin === DOCX_ORIGINS.local) return;
    if (batch.origin === DOCX_ORIGINS.comment) return;
    const touched = emptyTouched();
    collectTouched(batch.events, touched);
    merge(this.pending, touched);
    this.drift.remote(touched.text);
    this.flushSoon();
  }

  /**
   * Rewrites any binary `wordParts` `b64:` entries emitted by the WASM engine
   * (such as dropped/pasted images) into private `office_assets` uploads +
   * `opcAssets` descriptors so zero `b64:` payloads ever enter Loro.
   */
  private async offloadBinaryChanges(
    changes: readonly Change[]
  ): Promise<Change[]> {
    const hasBinary = changes.some(
      (change) =>
        change.t === 'entry' &&
        change.container === DOCX_LORO_CONTAINERS.parts &&
        ((typeof change.value === 'string' &&
          change.value.startsWith(BASE64_PREFIX)) ||
          (change.value === null &&
            this.doc.getMap(DOCX_LORO_CONTAINERS.assets).get(change.key) !==
              undefined))
    );
    if (!hasBinary) return changes as Change[];

    const rewritten: Change[] = [];
    for (const change of changes) {
      if (
        change.t === 'entry' &&
        change.container === DOCX_LORO_CONTAINERS.parts &&
        typeof change.value === 'string' &&
        change.value.startsWith(BASE64_PREFIX)
      ) {
        if (!this.options.uploadAsset) {
          throw new Error(
            `Cannot store binary part ${change.key} without uploadAsset configured.`
          );
        }
        const bytes = decodeBase64(change.value.slice(BASE64_PREFIX.length));
        const contentType = resolveBinaryPartContentType(
          this.doc,
          changes,
          change.key,
          bytes
        );
        const descriptor = await this.options.uploadAsset(bytes, contentType);
        rewritten.push({
          t: 'entry',
          container: DOCX_LORO_CONTAINERS.assets,
          key: change.key,
          value: JSON.stringify(descriptor),
        });
        if (
          this.doc.getMap(DOCX_LORO_CONTAINERS.parts).get(change.key) !==
          undefined
        ) {
          rewritten.push({
            t: 'entry',
            container: DOCX_LORO_CONTAINERS.parts,
            key: change.key,
            value: null,
          });
        }
        continue;
      }
      if (
        change.t === 'entry' &&
        change.container === DOCX_LORO_CONTAINERS.parts &&
        change.value === null &&
        this.doc.getMap(DOCX_LORO_CONTAINERS.assets).get(change.key) !==
          undefined
      ) {
        rewritten.push({
          t: 'entry',
          container: DOCX_LORO_CONTAINERS.assets,
          key: change.key,
          value: null,
        });
      }
      rewritten.push(change);
    }
    return rewritten;
  }

  /** Runs operations in the engine and publishes their changes. */
  apply(ops: EditOp[], group?: string): Promise<EditResult | null> {
    const run = this.serial(async () => {
      // Changes that arrived since the last flush first, and any arriving
      // while those are applied: the edit must be made against the shared
      // text as it is. From the last check on, nothing runs in between
      // until changes are caught as in flight.
      do await this.flushPending();
      while (hasPending(this.pending));
      this.drift.begin();
      let result: EditResult | null = null;
      let publishedChanges: Change[] = [];
      try {
        result = await this.engine.apply(ops, group);
        if (result?.changes.length) {
          publishedChanges = await this.offloadBinaryChanges(result.changes);
        }
      } catch (error) {
        this.drift.abort();
        if (result?.changes.length) {
          await this.rollbackEngineChanges(result.changes).catch(
            (rollbackError: unknown) => this.options.onError?.(rollbackError)
          );
        }
        throw error;
      }
      const seen = this.drift.finish();
      const local = new Map<string, DeltaOp[]>();
      if (publishedChanges.length) {
        writeChanges(this.doc, publishedChanges, (id, delta) => {
          local.set(id, delta);
          const remote = seen.get(id);
          if (!remote?.length) return delta;
          // The engine's copy of this paragraph missed those changes.
          this.pending.blocks.add(id);
          return TextDrift.rebase(delta, remote);
        });
        // Typing (or deleting) merges into one undo step while it goes on;
        // every other edit is a step of its own.
        this.undoManager?.setMergeInterval(
          group !== undefined && group === this.lastGroup ? MERGE_INTERVAL : 0
        );
        this.lastGroup = group;
        this.doc.commit({ origin: DOCX_ORIGINS.local });
      }
      this.drift.settle(seen, local);
      return result;
    });
    void run.then(
      () => this.flushSoon(),
      () => this.flushSoon()
    );
    return run;
  }

  /** Hands remote changes to the engine once nothing else is running. */
  private flushSoon() {
    if (this.flushing) return;
    if (!hasPending(this.pending)) return;
    this.flushing = true;
    void this.serial(async () => {
      this.flushing = false;
      await this.flushPending();
    }).catch((error: unknown) => {
      this.flushing = false;
      this.options.onError?.(error);
    });
  }

  /** Hands the engine every remote change it has not seen (serialized). */
  private async flushPending() {
    const touched = this.pending;
    this.pending = emptyTouched();
    const drift = this.drift.take();
    let hydratedAssets = false;
    if (touched.assets.size > 0) {
      const assetsMap = this.doc.getMap(DOCX_LORO_CONTAINERS.assets);
      for (const partPath of touched.assets) {
        const raw = assetsMap.get(partPath);
        if (raw === undefined || raw === null) {
          try {
            await this.engine.deleteAsset?.(partPath);
            hydratedAssets = true;
          } catch (error) {
            this.options.onError?.(error);
          }
          continue;
        }
        const descriptor = parseOpcAssetDescriptor(raw);
        if (!descriptor || !this.options.fetchAsset || !this.engine.putAsset) {
          continue;
        }
        try {
          const bytes = await this.options.fetchAsset(descriptor);
          await this.engine.putAsset(partPath, bytes);
          hydratedAssets = true;
        } catch (error) {
          this.options.onError?.(error);
        }
      }
    }
    const changes = remoteChanges(this.doc, touched).map((change) => {
      if (change.t !== 'block') return change;
      const deltas = drift.get(change.block.id);
      return deltas?.length ? { ...change, deltas } : change;
    });
    if (!changes.length && !hydratedAssets) return;
    const result = await this.engine.applyRemote(changes);
    const restored = this.restored;
    this.restored = undefined;
    if (result) this.options.onRemote?.(result, restored);
  }

  /** Resolves once every queued engine call has finished. */
  idle(): Promise<void> {
    return this.chain.then(() => undefined);
  }

  /** Undoes this peer's last step in the shared document. */
  undo(): boolean {
    return this.undoManager?.undo() ?? false;
  }

  /** Redoes this peer's last undone step. */
  redo(): boolean {
    return this.undoManager?.redo() ?? false;
  }

  canUndo(): boolean {
    return this.undoManager?.canUndo() ?? false;
  }

  canRedo(): boolean {
    return this.undoManager?.canRedo() ?? false;
  }
}
