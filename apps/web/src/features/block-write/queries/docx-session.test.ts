import { noopChatter } from '@macro-inc/collaboration/collab/chatter';
import type { SnapshotStore } from '@macro-inc/collaboration/collab/snapshot-store';
import { InMemoryWALStore } from '@macro-inc/collaboration/collab/wal';
import { zipSync } from 'fflate';
import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createDocxSession, type DocxSessionState } from './docx-session';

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

const encode = (text: string) => new TextEncoder().encode(text);
const officePackage = (part: string) =>
  zipSync({
    '[Content_Types].xml': encode('<Types/>'),
    [part]: encode('<document/>'),
  });
const WORD_PACKAGE = officePackage('word/document.xml');

let dispose: (() => void) | undefined;
afterEach(() => dispose?.());

function open(original: Uint8Array, canEdit = true) {
  const buildSeed = vi.fn(async () => new Uint8Array());
  const connect = vi.fn(() => {
    throw new Error('not connected in this test');
  });
  const session = createRoot((disposeRoot) => {
    dispose = disposeRoot;
    return createDocxSession({
      documentId: 'doc-1',
      canEdit: () => canEdit,
      canComment: () => canEdit,
      exists: async () => false,
      fetchOriginal: async () => original,
      buildSeed,
      initialize: async () => {},
      connect,
      persistence: {
        snapshots: new MemorySnapshots(),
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
  return { settled, buildSeed, connect };
}

describe('createDocxSession', () => {
  it.each([
    ['a legacy .doc', new Uint8Array([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1])],
    ['a PDF', encode('%PDF-1.7\n')],
    ['a spreadsheet', officePackage('xl/workbook.xml')],
  ])(
    'leaves %s named .docx to its preview without seeding it',
    async (_name, original) => {
      const { settled, buildSeed, connect } = open(original);

      expect(await settled()).toEqual({ t: 'not-word' });
      expect(buildSeed).not.toHaveBeenCalled();
      expect(connect).not.toHaveBeenCalled();
    }
  );

  it('still shows a Word package to someone who can only read it', async () => {
    const { settled } = open(WORD_PACKAGE, false);

    expect(await settled()).toEqual({ t: 'original', bytes: WORD_PACKAGE });
  });
});
