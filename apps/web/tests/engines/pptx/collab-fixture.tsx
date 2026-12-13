/**
 * One collaborator of a shared presentation: the real editor over the real
 * sync service (the compiled Rust worker in Miniflare, see `sync-server.ts`),
 * without the app shell. Query parameters name the document, the user, and
 * the worker's URLs and token; `window.pptxFixture` exposes the engine and
 * the shared document to tests. With `files` (a `startFileStore` URL) the
 * stored file is versioned as the storage service versions it, and
 * `externalEdit` stores an edit the way an AI edit does: a new version no
 * open editor is told about.
 */

import {
  closePresentation,
  enableCollab,
  openPresentation,
} from '@core/pptx-engine/client';
import type { EditOp, OpcAssetDescriptor } from '@core/pptx-engine/types';
import { noopChatter } from '@macro-inc/collaboration/collab/chatter';
import type { SnapshotStore } from '@macro-inc/collaboration/collab/snapshot-store';
import { InMemoryWALStore } from '@macro-inc/collaboration/collab/wal';
import { InitializeFromSnapshotRequest } from '@macro-inc/collaboration/sync-service/generated/schema';
import { createSyncSocket } from '@macro-inc/collaboration/sync-service/socket';
import {
  mapToSyncStatus,
  SyncServiceSource,
} from '@macro-inc/collaboration/sync-service/source';
import { createWebsocketStateSignal } from '@macro-inc/collaboration/websocket/solid/state-signal';
import { LoroDoc } from 'loro-crdt';
import { createSignal, Match, onCleanup, Show, Switch } from 'solid-js';
import {
  PptxEditorProvider,
  type PresentationEngine,
} from '../../../src/features/block-pptx/context/pptx-editor-context';
import {
  offloadAssetChanges,
  readEntries,
  writeEntryChanges,
} from '../../../src/features/block-pptx/core/collab-entries';
import { createPresentationCollabSession } from '../../../src/features/block-pptx/queries/presentation-collab';
import {
  openCollaborativePresentation,
  openWorkerPresentation,
} from '../../../src/features/block-pptx/queries/presentation-engine';
import { PptxEditor } from '../../../src/features/block-pptx/views/pptx-editor';

class MemorySnapshots implements SnapshotStore<Uint8Array> {
  private value: Uint8Array | null = null;
  async save(snapshot: Uint8Array) {
    this.value = snapshot;
  }
  async load() {
    return this.value;
  }
  async delete() {
    this.value = null;
  }
}

interface StoredPresentation {
  bytes: ArrayBuffer;
  version: number;
}
type PresentationSaveOutcome = { saved: number } | { conflict: number };
interface FileStore {
  latest: () => Promise<StoredPresentation>;
  version: (version: number) => Promise<ArrayBuffer>;
  save: (
    bytes: Uint8Array,
    expectedVersion: number
  ) => Promise<PresentationSaveOutcome>;
}

/** The test's versioned file store (`startFileStore`) for one document. */
function remoteFiles(url: string, documentId: string): FileStore {
  return {
    latest: async () => {
      const response = await fetch(`${url}${documentId}/latest`);
      const { version, bytes } = (await response.json()) as {
        version: number;
        bytes: string;
      };
      return {
        version,
        bytes: Uint8Array.from(atob(bytes), (c) => c.charCodeAt(0)).buffer,
      };
    },
    version: async (version) =>
      (await fetch(`${url}${documentId}/${version}`)).arrayBuffer(),
    save: async (bytes, expectedVersion) => {
      const response = await fetch(
        `${url}${documentId}?expectedVersion=${expectedVersion}`,
        { method: 'PUT', body: bytes as BodyInit }
      );
      const answer = (await response.json()) as {
        version?: number;
        latestVersion?: number;
      };
      if (response.status === 409)
        return { conflict: answer.latestVersion ?? 0 };
      if (!response.ok || answer.version === undefined)
        throw new Error(`save failed: ${response.status}`);
      return { saved: answer.version };
    },
  };
}

/** Without a file store: the deck at version 1, saves kept nowhere. */
function memoryFiles(deck: Promise<ArrayBuffer>): FileStore {
  let latest = 1;
  return {
    latest: async () => ({ bytes: (await deck).slice(0), version: latest }),
    version: async () => (await deck).slice(0),
    save: async () => ({ saved: ++latest }),
  };
}

const shortName = (id: string | undefined) =>
  (id ?? '')
    .replace(/^macro\|/, '')
    .split('@')[0]
    .replace(/^./, (c) => c.toUpperCase()) || 'Someone';

export function CollabFixture(props: {
  params: URLSearchParams;
  deckUrl: string;
}) {
  const documentId = props.params.get('document') ?? 'local';
  const worker = props.params.get('worker') ?? '';
  const socketUrl = props.params.get('socket') ?? '';
  const token = props.params.get('token') ?? '';
  const user = props.params.get('user') ?? 'macro|alice@example.com';
  const readonly = props.params.has('readonly');
  const [engine, setEngine] = createSignal<PresentationEngine>();
  const [errors, setErrors] = createSignal<string[]>([]);
  const deckBytes = fetch(props.deckUrl).then((r) => r.arrayBuffer());
  const filesUrl = props.params.get('files');
  const files = filesUrl
    ? remoteFiles(filesUrl, documentId)
    : memoryFiles(deckBytes);
  /** The stored version this editor opened. */
  const opened = files.latest();
  const [saves] = createSignal(0);

  /** Stores `ops` applied to the latest version, as an AI edit does. */
  async function externalEdit(ops: EditOp[]) {
    const latest = await files.latest();
    const other = await openWorkerPresentation(latest.bytes);
    try {
      const { result } = await other.apply(ops);
      if (!result) throw new Error('The edit was refused.');
      const outcome = await files.save(await other.save(), latest.version);
      if (!('saved' in outcome)) throw new Error('The edit lost a race.');
      return result;
    } finally {
      other.close();
    }
  }

  const assets = new Map<string, Uint8Array>();
  let assetSeq = 0;
  const uploadAsset = async (
    bytes: Uint8Array,
    contentType: string
  ): Promise<OpcAssetDescriptor> => {
    const sha256 = (++assetSeq).toString(16).padStart(64, '0');
    assets.set(sha256, bytes.slice());
    return {
      blob_ref: `doc:${sha256}`,
      sha256,
      content_type: contentType,
      byte_len: bytes.byteLength,
    };
  };
  const fetchAsset = async (desc: OpcAssetDescriptor): Promise<Uint8Array> => {
    const data = assets.get(desc.sha256);
    if (!data) throw new Error(`Missing fixture asset ${desc.sha256}`);
    return data;
  };

  const session = createPresentationCollabSession({
    documentId,
    userId: user,
    canEdit: () => !readonly,
    displayName: shortName,
    openDocument: async () => {
      const exists = (
        await fetch(`${worker}document/${documentId}/exists`, {
          method: 'HEAD',
        })
      ).ok;
      if (exists) return;
      const stored = await opened;
      const seedDoc = new LoroDoc();
      const key = `collab-seed-${Date.now().toString(36)}-${assetSeq++}`;
      try {
        await openPresentation(key, stored.bytes.slice(0));
        const changes = await offloadAssetChanges(
          seedDoc,
          await enableCollab(key, 1, 3),
          uploadAsset
        );
        writeEntryChanges(seedDoc, changes, 'pptx-seed');
      } finally {
        closePresentation(key);
      }
      const snapshot = seedDoc.export({ mode: 'snapshot' });
      const response = await fetch(
        `${worker}document/${documentId}/initialize`,
        {
          method: 'POST',
          headers: { Authorization: `Bearer ${token}` },
          body: new Uint8Array(
            InitializeFromSnapshotRequest.encode({ snapshot })
          ),
        }
      );
      if (!response.ok) {
        const existsNow = (
          await fetch(`${worker}document/${documentId}/exists`, {
            method: 'HEAD',
          })
        ).ok;
        if (!existsNow)
          throw new Error(`initialize failed: ${response.status}`);
      }
    },
    connect: () => {
      const socket = createSyncSocket(socketUrl);
      const state = createWebsocketStateSignal(socket);
      const source = new SyncServiceSource(socket, documentId, {
        status: () => mapToSyncStatus(state()),
      });
      return { source, doInitialSync: source.doInitialSync };
    },
    persistence: {
      snapshots: new MemorySnapshots(),
      wal: new InMemoryWALStore<Uint8Array>(),
      // Collaborators reach each other only through the sync service, even
      // when two of them share an origin (the side-by-side demo).
      makeChatter: () => noopChatter(),
    },
  });

  const doc = () => {
    const state = session.state();
    return state.t === 'ready' ? state.doc : undefined;
  };

  const storedOutline = async () => {
    const stored = await openWorkerPresentation((await files.latest()).bytes);
    try {
      return await stored.outline();
    } finally {
      stored.close();
    }
  };

  window.pptxFixture = {
    saved: () => null,
    saves,
    renders: () => [],
    engine,
    errors,
    notices: () => [],
    externalEdit,
    storedOutline,
    collab: {
      status: session.collaboration.status,
      peers: session.collaboration.peers,
      ready: () => !!engine(),
      entries: () => {
        const current = doc();
        return current ? readEntries(current) : {};
      },
      storedOutline,
    },
  };

  return (
    <div class="flex h-screen flex-col bg-page text-ink">
      <header class="flex h-11 shrink-0 items-center gap-3 border-edge-muted border-b px-3 text-sm">
        <span class="font-semibold">{shortName(user)}</span>
        <span class="text-ink-muted text-xs" data-testid="fixture-collab">
          {session.collaboration.status()}
        </span>
      </header>
      <main class="min-h-0 flex-1">
        <Switch
          fallback={
            <div class="p-6 text-ink-muted text-sm">{session.state().t}</div>
          }
        >
          <Match when={doc()} keyed>
            {(ready) => {
              let closed = false;
              void openCollaborativePresentation(ready, {
                fetchAsset,
                uploadAsset,
                onError: (e) => setErrors((list) => [...list, String(e)]),
              }).then(
                (e) => (closed ? e.close() : setEngine(e)),
                (e: unknown) => setErrors((list) => [...list, String(e)])
              );
              onCleanup(() => {
                closed = true;
                engine()?.close();
                setEngine(undefined);
              });
              return (
                <Show when={engine()} keyed>
                  {(e) => (
                    <PptxEditorProvider
                      context={{
                        engine: e,
                        canEdit: () => !readonly,
                        fileName: () => 'Presentation.pptx',
                        download: () => {},
                        exportPresentation: async () => {},
                        notifyError: (message) =>
                          setErrors((list) => [...list, message]),
                        collaboration: session.collaboration,
                        currentUser: () => ({ name: shortName(user) }),
                      }}
                    >
                      <PptxEditor />
                    </PptxEditorProvider>
                  )}
                </Show>
              );
            }}
          </Match>
        </Switch>
      </main>
    </div>
  );
}
