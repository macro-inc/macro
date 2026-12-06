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

import type { EditOp } from '@core/pptx-engine/types';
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
  type PresentationSaveOutcome,
  type StoredPresentation,
} from '../context/pptx-editor-context';
import { readEntries } from '../core/collab-entries';
import { createPresentationCollabSession } from '../queries/presentation-collab';
import {
  buildPresentationSeed,
  openCollaborativePresentation,
  openWorkerPresentation,
} from '../queries/presentation-engine';
import { PptxEditor } from '../views/pptx-editor';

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
  const [saves, setSaves] = createSignal(0);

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

  // `reads=1`: stands in for a version that reads format 1 only (and shares
  // presence as versions did before presence said what they read).
  const reads = props.params.get('reads');
  const upgrade = props.params.get('upgrade');
  const session = createPresentationCollabSession({
    documentId,
    userId: user,
    canEdit: () => !readonly,
    olderVersion: reads ? { readsFormat: Number(reads) } : undefined,
    displayName: shortName,
    exists: async () =>
      (
        await fetch(`${worker}document/${documentId}/exists`, {
          method: 'HEAD',
        })
      ).ok,
    buildSeed: async () => {
      const stored = await opened;
      // The seed takes its bytes; the editor opens the same version later.
      return buildPresentationSeed(
        { bytes: stored.bytes.slice(0), version: stored.version },
        () => new LoroDoc(),
        // `format=2`: seed in the shared texts layout.
        props.params.get('format') === '2' ? 2 : 1
      );
    },
    initialize: async (snapshot) => {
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
      if (!response.ok)
        throw new Error(`initialize failed: ${response.status}`);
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
      state: () => {
        const state = session.state();
        return state.t === 'error' ? `error: ${state.message}` : state.t;
      },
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
              let version = 1;
              void opened
                .then((stored) => {
                  version = stored.version;
                  return openCollaborativePresentation(ready, {
                    stored,
                    fetchVersion: files.version,
                    onCatchUpFailed: (e) =>
                      setErrors((list) => [...list, String(e)]),
                    // `upgrade=1`: as the app does with the flag on;
                    // `upgrade=force`: whoever else is in the room.
                    upgrade: () =>
                      upgrade === 'force' ||
                      (upgrade === '1' && session.othersRead(2)),
                  });
                })
                .then(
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
                        persist: async (bytes, expected) => {
                          const outcome = await files.save(bytes, expected);
                          if ('saved' in outcome) setSaves((n) => n + 1);
                          return outcome;
                        },
                        storedVersion: version,
                        fetchLatest: files.latest,
                        canEdit: () => !readonly,
                        fileName: () => 'Presentation.pptx',
                        download: () => {},
                        notifyError: (message) =>
                          setErrors((list) => [...list, message]),
                        // Saves only on demand unless `autosave` gives a delay.
                        autosaveDelay: Number(
                          props.params.get('autosave') ?? 0
                        ),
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
