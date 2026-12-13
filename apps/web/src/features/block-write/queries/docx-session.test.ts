import { ThrownResultError } from '@core/util/result';
import { noopChatter } from '@macro-inc/collaboration/collab/chatter';
import type { SnapshotStore } from '@macro-inc/collaboration/collab/snapshot-store';
import {
  SyncError,
  SyncSourceStatus,
} from '@macro-inc/collaboration/collab/source';
import { InMemoryWALStore } from '@macro-inc/collaboration/collab/wal';
import { LoroDoc } from 'loro-crdt';
import { errAsync, okAsync } from 'neverthrow';
import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { DOCX_LORO_CONTAINERS } from '../core/docx-loro';
import {
  createDocxSession,
  type DocxConnection,
  type DocxSessionState,
} from './docx-session';

class MemorySnapshots implements SnapshotStore<Uint8Array> {
  constructor(private value: Uint8Array | null = null) {}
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

function makeSnapshot(formatVersion: number): Uint8Array {
  const doc = new LoroDoc();
  doc.getMap(DOCX_LORO_CONTAINERS.meta).set('formatVersion', formatVersion);
  doc.commit();
  return doc.export({ mode: 'snapshot' });
}

function fakeConnection(snapshot: Uint8Array): DocxConnection {
  return {
    source: {
      documentId: 'doc-1',
      status: () => SyncSourceStatus.Connected,
      listen: () => () => {},
      pushUpdate: async () => true,
      pushAwareness: () => {},
      registerPeerId: () => {},
      requestUpdatesSince: () => errAsync(SyncError.connectionFailed()),
      requestSnapshot: () => errAsync(SyncError.connectionFailed()),
      reconnect: () => {},
      cleanup: () => {},
    },
    doInitialSync: () =>
      okAsync({ snapshot, awareness: new Uint8Array(), peerId: 1n }),
  };
}

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  vi.restoreAllMocks();
});

function open(options: {
  openDocument?: () => Promise<unknown>;
  connect?: () => DocxConnection;
  cachedSnapshot?: Uint8Array | null;
  canEdit?: boolean;
}) {
  const openDocument = vi.fn(options.openDocument ?? (async () => ({})));
  const connect = vi.fn(
    options.connect ?? (() => fakeConnection(makeSnapshot(3)))
  );
  const canEdit = options.canEdit ?? true;
  const session = createRoot((disposeRoot) => {
    dispose = disposeRoot;
    return createDocxSession({
      documentId: 'doc-1',
      canEdit: () => canEdit,
      canComment: () => canEdit,
      openDocument,
      connect,
      persistence: {
        snapshots: new MemorySnapshots(options.cachedSnapshot ?? null),
        wal: new InMemoryWALStore<Uint8Array>(),
        makeChatter: () => noopChatter(),
      },
    });
  });
  const settled = () =>
    vi.waitFor(() => {
      const state: DocxSessionState = session.state();
      if (state.t === 'loading') throw new Error('still loading');
      return state;
    });
  return { settled, openDocument, connect };
}

describe('createDocxSession', () => {
  it('calls server openDocument before connecting when no v3 cache exists', async () => {
    const order: string[] = [];
    const { settled, openDocument, connect } = open({
      openDocument: async () => {
        order.push('open');
      },
      connect: () => {
        order.push('connect');
        return fakeConnection(makeSnapshot(3));
      },
    });

    const state = await settled();
    expect(state.t).toBe('ready');
    expect(openDocument).toHaveBeenCalledTimes(1);
    expect(connect).toHaveBeenCalledTimes(1);
    expect(order).toEqual(['open', 'connect']);
  });

  it('starts immediately from a cached v3 snapshot without calling openDocument', async () => {
    const { settled, openDocument } = open({
      cachedSnapshot: makeSnapshot(3),
    });

    const state = await settled();
    expect(state.t).toBe('ready');
    expect(openDocument).not.toHaveBeenCalled();
  });

  it('calls server openDocument when cached snapshot is pre-v3 so server migrates in-place', async () => {
    const { settled, openDocument } = open({
      cachedSnapshot: makeSnapshot(2),
    });

    const state = await settled();
    expect(state.t).toBe('ready');
    expect(openDocument).toHaveBeenCalledTimes(1);
  });

  it('falls back to PDF preview when office_runtime reports unsupported file type (BAD_REQUEST)', async () => {
    const { settled, connect } = open({
      openDocument: async () => {
        throw new ThrownResultError([
          { code: 'BAD_REQUEST', message: 'unsupported office file type' },
        ]);
      },
    });

    expect(await settled()).toEqual({ t: 'not-word' });
    expect(connect).not.toHaveBeenCalled();
  });

  it.each([
    ['NOT_FOUND', 'The original file is no longer available. Upload it again.'],
    [
      'CONFLICT',
      'This document is still processing. Try opening it again shortly.',
    ],
    [
      'PAYLOAD_TOO_LARGE',
      'This document is too large to open in the live editor. You can still download it from the file menu.',
    ],
    ['SERVER_ERROR', 'Unable to open this document.'],
  ])('surfaces openDocument failure (%s)', async (code, message) => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    const { settled, connect } = open({
      openDocument: async () => {
        throw new ThrownResultError([{ code, message: 'refused' }]);
      },
    });

    expect(await settled()).toEqual({ t: 'error', message });
    expect(connect).not.toHaveBeenCalled();
  });
});
