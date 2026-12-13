import type {
  CollabChange,
  CollabEntries,
  EditResult,
  OpcAssetDescriptor,
  TextEntry,
} from '@core/pptx-engine/types';
import { ThrownResultError } from '@core/util/result';
import { noopChatter } from '@macro-inc/collaboration/collab/chatter';
import type { SnapshotStore } from '@macro-inc/collaboration/collab/snapshot-store';
import { SyncSourceStatus } from '@macro-inc/collaboration/collab/source';
import { InMemoryWALStore } from '@macro-inc/collaboration/collab/wal';
import { LoroDoc } from 'loro-crdt';
import { okAsync } from 'neverthrow';
import { createRoot } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { createMediaUrls } from '../primitives/create-media-urls';
import { createPresentationCollabSession } from '../queries/presentation-collab';
import {
  type CollaborativeWorker,
  openCollaborativePresentation,
} from '../queries/presentation-engine';
import {
  assetHydration,
  changesFromEvent,
  collectTouched,
  currentChanges,
  emptyTouched,
  offloadAssetChanges,
  parseAssetDescriptor,
  presentationFormat,
  readEntries,
  readTextEntry,
  writeEntryChanges,
} from './collab-entries';

describe('collab entries', () => {
  it('writes, reads, and reports changes between peers', () => {
    const alice = new LoroDoc();
    writeEntryChanges(alice, [
      { container: 'pptxMeta', key: 'format', value: '1' },
      { container: 'pptxShapes', key: '/ppt/slides/slide1.xml|2', value: 'a' },
      { container: 'notPresentation', key: 'x', value: 'ignored' },
    ]);
    expect(presentationFormat(alice)).toBe(1);
    expect(readEntries(alice).pptxShapes).toEqual({
      '/ppt/slides/slide1.xml|2': 'a',
    });

    const bob = new LoroDoc();
    bob.import(alice.export({ mode: 'snapshot' }));
    const seen: ReturnType<typeof changesFromEvent>[] = [];
    bob.subscribe((batch) => seen.push(changesFromEvent(bob, batch)));
    writeEntryChanges(alice, [
      { container: 'pptxShapes', key: '/ppt/slides/slide1.xml|2', value: null },
      { container: 'pptxShapes', key: '/ppt/slides/slide1.xml|9', value: 'b' },
    ]);
    bob.import(alice.export({ mode: 'update', from: bob.oplogVersion() }));
    expect(seen.flat()).toEqual(
      expect.arrayContaining([
        {
          container: 'pptxShapes',
          key: '/ppt/slides/slide1.xml|2',
          value: null,
        },
        {
          container: 'pptxShapes',
          key: '/ppt/slides/slide1.xml|9',
          value: 'b',
        },
      ])
    );
    expect(readEntries(bob)).toEqual(readEntries(alice));
  });

  it('reports no format before seeding', () => {
    expect(presentationFormat(new LoroDoc())).toBeUndefined();
  });

  it('reads a format that is not a whole number as newer than any', () => {
    const format = (value: string) => {
      const doc = new LoroDoc();
      doc.getMap('pptxMeta').set('format', value);
      return presentationFormat(doc);
    };
    expect(format('2')).toBe(2);
    expect(format('1.0')).toBe(Number.POSITIVE_INFINITY);
    expect(format('two')).toBe(Number.POSITIVE_INFINITY);
  });

  it('shares texts as rich text, and edits to them merge', () => {
    const key = '/ppt/slides/slide1.xml|2|2';
    const entry: TextEntry = {
      raw: '<p:txBody/>',
      hash: 'h',
      tag: 'p:txBody',
      head: '<a:bodyPr/>',
      text: [
        { insert: 'Title', attributes: { 'ra:b': '1' } },
        { insert: '\n', attributes: { p: '<a:pPr/>' } },
      ],
    };
    const alice = new LoroDoc();
    writeEntryChanges(alice, [
      { container: 'pptxMeta', key: 'format', value: '2' },
      { text: key, op: 'set', entry },
    ]);
    const snapshot: CollabEntries = {
      pptxMeta: { format: '2' },
      pptxText: { [key]: entry },
    };
    expect(readEntries(alice)).toMatchObject(snapshot);

    const bob = new LoroDoc();
    bob.import(alice.export({ mode: 'snapshot' }));
    // Both type in the title at once: Alice at the end, Bob at the start.
    writeEntryChanges(alice, [
      {
        text: key,
        op: 'update',
        delta: [{ retain: 5 }, { insert: '!', attributes: { 'ra:b': '1' } }],
      },
    ]);
    writeEntryChanges(bob, [
      {
        text: key,
        op: 'update',
        head: '<a:bodyPr wrap="none"/>',
        delta: [{ insert: 'A ' }],
      },
    ]);
    const touched = emptyTouched();
    alice.subscribe((batch) => collectTouched(batch.events, touched));
    alice.import(bob.export({ mode: 'update', from: alice.oplogVersion() }));
    bob.import(alice.export({ mode: 'update', from: bob.oplogVersion() }));
    expect(readTextEntry(alice, key)).toEqual(readTextEntry(bob, key));
    expect(readTextEntry(alice, key)).toEqual({
      ...entry,
      head: '<a:bodyPr wrap="none"/>',
      text: [
        { insert: 'A ' },
        { insert: 'Title!', attributes: { 'ra:b': '1' } },
        { insert: '\n', attributes: { p: '<a:pPr/>' } },
      ],
    });
    // Alice's engine hears of Bob's change: the delta, and the text whole.
    expect(touched.deltas.get(key)).toEqual([[{ insert: 'A ' }]]);
    expect(currentChanges(alice, touched)).toEqual([
      { text: key, op: 'set', entry: readTextEntry(alice, key) },
    ]);
  });

  it('rebases a text edit made against an older text, and deletes texts', () => {
    const key = 'k';
    const doc = new LoroDoc();
    writeEntryChanges(doc, [
      {
        text: key,
        op: 'set',
        entry: {
          raw: '',
          hash: '',
          tag: 'p:txBody',
          head: '',
          text: [{ insert: 'ab\n' }],
        },
      },
    ]);
    writeEntryChanges(
      doc,
      [{ text: key, op: 'update', delta: [{ retain: 1 }, { insert: 'c' }] }],
      undefined,
      { adjust: (_, delta) => [{ retain: 1 }, ...delta] }
    );
    // The edit was made before an `a` reached this text: it shifts past it.
    expect(readTextEntry(doc, key)?.text).toEqual([{ insert: 'abc\n' }]);
    // An edit that doesn't fit the text, or one dropped, is reported; what
    // else the batch wrote is committed.
    const unwritten: string[] = [];
    writeEntryChanges(
      doc,
      [
        { text: key, op: 'update', delta: [{ retain: 99 }, { insert: 'x' }] },
        { container: 'pptxShapes', key: 's', value: 'v' },
      ],
      undefined,
      { onUnwritten: (k) => unwritten.push(k) }
    );
    writeEntryChanges(
      doc,
      [{ text: key, op: 'update', delta: [{ insert: 'y' }] }],
      undefined,
      { adjust: () => null, onUnwritten: (k) => unwritten.push(k) }
    );
    expect(unwritten).toEqual([key, key]);
    expect(readTextEntry(doc, key)?.text).toEqual([{ insert: 'abc\n' }]);
    expect(readEntries(doc).pptxShapes).toEqual({ s: 'v' });
    const seen: ReturnType<typeof changesFromEvent>[] = [];
    doc.subscribe((batch) => seen.push(changesFromEvent(doc, batch)));
    writeEntryChanges(doc, [{ text: key, op: 'delete' }]);
    expect(readTextEntry(doc, key)).toBeNull();
    expect(seen.flat()).toEqual([{ text: key, op: 'delete' }]);
    // An edit to a text a peer deleted goes with it.
    writeEntryChanges(doc, [
      { text: key, op: 'update', delta: [{ insert: 'x' }] },
    ]);
    expect(readTextEntry(doc, key)).toBeNull();
  });

  it('uploads pending assets and writes only their descriptors', async () => {
    const doc = new LoroDoc();
    writeEntryChanges(doc, [
      { container: 'pptxTypes', key: 'default|jpeg', value: 'image/jpeg' },
    ]);
    const png = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 1, 2]);
    const uploads: { bytes: number[]; contentType: string }[] = [];
    const changes = await offloadAssetChanges(
      doc,
      [
        // An override in the same batch wins over the extension's default.
        {
          container: 'pptxTypes',
          key: 'override|/ppt/media/image2.jpeg',
          value: 'image/png',
        },
        {
          container: 'opcAssets',
          key: '/ppt/media/image2.jpeg',
          value: `b64:${btoa(String.fromCharCode(...png))}`,
        },
        // No content type entry: the bytes say what it is.
        {
          container: 'opcAssets',
          key: '/ppt/media/image3.bin',
          value: `b64:${btoa(String.fromCharCode(...png))}`,
        },
        { container: 'opcAssets', key: '/ppt/media/old.png', value: null },
        {
          container: 'pptxShapes',
          key: '/ppt/slides/slide1.xml|4',
          value: 'x',
        },
      ],
      async (bytes, contentType) => {
        uploads.push({ bytes: [...bytes], contentType });
        return {
          blob_ref: `doc:${'a'.repeat(64)}`,
          sha256: 'a'.repeat(64),
          content_type: contentType,
          byte_len: bytes.byteLength,
        };
      }
    );
    expect(uploads).toEqual([
      { bytes: [...png], contentType: 'image/png' },
      { bytes: [...png], contentType: 'image/png' },
    ]);
    writeEntryChanges(doc, changes);
    const entries = readEntries(doc);
    expect(
      parseAssetDescriptor(entries.opcAssets['/ppt/media/image2.jpeg'])
    ).toEqual({
      blob_ref: `doc:${'a'.repeat(64)}`,
      sha256: 'a'.repeat(64),
      content_type: 'image/png',
      byte_len: 6,
    });
    expect(
      Object.values(entries).some((map) =>
        Object.values(map).some(
          (value) => typeof value === 'string' && value.startsWith('b64:')
        )
      )
    ).toBe(false);
    expect(entries.pptxShapes).toEqual({ '/ppt/slides/slide1.xml|4': 'x' });
  });

  it('rejects the batch when an upload fails, and never writes base64', async () => {
    const doc = new LoroDoc();
    const pending = {
      container: 'opcAssets',
      key: '/ppt/media/image1.png',
      value: 'b64:iVBORw==',
    };
    await expect(
      offloadAssetChanges(doc, [pending], async () => {
        throw new Error('offline');
      })
    ).rejects.toThrow('offline');
    expect(() => writeEntryChanges(doc, [pending])).toThrow(/was not uploaded/);
    await expect(
      offloadAssetChanges(
        doc,
        [{ ...pending, container: 'pptxParts' }],
        async () => {
          throw new Error('never called');
        }
      )
    ).rejects.toThrow(/must be stored in opcAssets/);
    expect(readEntries(doc).opcAssets).toEqual({});
  });

  it('hydrates pictures and fonts on open, other parts on demand, never media', () => {
    const descriptor = (content_type: string) => ({
      blob_ref: `doc:${'b'.repeat(64)}`,
      sha256: 'b'.repeat(64),
      content_type,
      byte_len: 1,
    });
    expect(
      assetHydration('/ppt/media/image1.png', descriptor('image/png'))
    ).toBe('open');
    expect(
      assetHydration(
        '/ppt/fonts/font1.fntdata',
        descriptor('application/x-fontdata')
      )
    ).toBe('open');
    expect(
      assetHydration('/ppt/media/media1.mp4', descriptor('video/mp4'))
    ).toBe('never');
    expect(
      assetHydration('/ppt/media/media2.mp3', descriptor('audio/mpeg'))
    ).toBe('never');
    expect(
      assetHydration(
        '/ppt/embeddings/Microsoft_Excel_Worksheet.xlsx',
        descriptor(
          'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet'
        )
      )
    ).toBe('demand');
    expect(parseAssetDescriptor('{"blob_ref":"doc:x"}')).toBeUndefined();
    expect(parseAssetDescriptor('b64:AAAA')).toBeUndefined();
  });
});

describe('collaborative presentation Format 3 assets', () => {
  const desc = (sha: string, content_type: string): OpcAssetDescriptor => ({
    blob_ref: `doc:${sha}`,
    sha256: sha,
    content_type,
    byte_len: 4,
  });

  const emptyResult: EditResult = {
    created: [],
    changedSlides: [],
    structureChanged: false,
    replaced: 0,
  };

  function makeWorker() {
    const opened: Array<{
      entries: CollabEntries;
      assets: Record<string, Uint8Array>;
    }> = [];
    const registered: Array<{ part: string; bytes: Uint8Array }> = [];
    const removed: string[] = [];
    const appliedCollab: CollabChange[][] = [];
    let nextApplyChanges: CollabChange[] = [];

    const worker: CollaborativeWorker = {
      open: async (_key, entries, _seed, assets) => {
        opened.push({ entries, assets });
      },
      apply: async () => ({
        result: { ...emptyResult, changedSlides: [256] },
        history: { canUndo: true, canRedo: false },
        changes: nextApplyChanges,
      }),
      applyCollab: async (_key, changes) => {
        appliedCollab.push(changes);
        return emptyResult;
      },
      registerAsset: async (_key, part, bytes) => {
        registered.push({ part, bytes });
      },
      removeAsset: async (_key, part) => {
        removed.push(part);
      },
      embeddedBytes: async () => new Uint8Array([9, 9]),
      close: () => {},
    };

    return {
      worker,
      opened,
      registered,
      removed,
      appliedCollab,
      setNextApplyChanges: (changes: CollabChange[]) => {
        nextApplyChanges = changes;
      },
    };
  }

  it('hydrates images and fonts on open via Promise.allSettled, skips video/audio, and buffers remote edits during open', async () => {
    const doc = new LoroDoc();
    const imgSha = '1'.repeat(64);
    const badSha = '2'.repeat(64);
    const fontSha = '3'.repeat(64);
    const videoSha = '4'.repeat(64);
    const lateSha = '5'.repeat(64);
    writeEntryChanges(doc, [
      { container: 'pptxMeta', key: 'format', value: '3' },
      {
        container: 'opcAssets',
        key: '/ppt/media/image1.png',
        value: JSON.stringify(desc(imgSha, 'image/png')),
      },
      {
        container: 'opcAssets',
        key: '/ppt/media/missing.png',
        value: JSON.stringify(desc(badSha, 'image/png')),
      },
      {
        container: 'opcAssets',
        key: '/ppt/fonts/font1.fntdata',
        value: JSON.stringify(desc(fontSha, 'application/x-fontdata')),
      },
      {
        container: 'opcAssets',
        key: '/ppt/media/clip.mp4',
        value: JSON.stringify(desc(videoSha, 'video/mp4')),
      },
    ]);

    let releaseImage: () => void = () => {};
    const imageGate = new Promise<void>((resolve) => {
      releaseImage = resolve;
    });
    const fetchedShas: string[] = [];
    const errors: unknown[] = [];
    const fake = makeWorker();

    const opening = openCollaborativePresentation(doc, {
      worker: fake.worker,
      fetchAsset: async (descriptor) => {
        fetchedShas.push(descriptor.sha256);
        if (descriptor.sha256 === imgSha) {
          await imageGate;
          return new Uint8Array([0x89, 0x50, 0x4e, 0x47]);
        }
        if (descriptor.sha256 === badSha) {
          throw new Error('404 missing');
        }
        return new Uint8Array([1, 2, 3, 4]);
      },
      uploadAsset: async () => desc(imgSha, 'image/png'),
      onError: (e) => errors.push(e),
    });

    // While initial assets are fetching, a remote peer edits a shape and adds an image.
    const peer = new LoroDoc();
    peer.import(doc.export({ mode: 'snapshot' }));
    writeEntryChanges(peer, [
      {
        container: 'pptxShapes',
        key: '/ppt/slides/slide1.xml|9',
        value: 'remote',
      },
      {
        container: 'opcAssets',
        key: '/ppt/media/late.png',
        value: JSON.stringify(desc(lateSha, 'image/png')),
      },
    ]);
    doc.import(peer.export({ mode: 'update', from: doc.oplogVersion() }));

    releaseImage();
    const engine = await opening;

    // Image & font hydrated; missing asset reported without aborting; video never fetched.
    expect(Object.keys(fake.opened[0].assets).sort()).toEqual([
      '/ppt/fonts/font1.fntdata',
      '/ppt/media/image1.png',
    ]);
    expect(fetchedShas).not.toContain(videoSha);
    expect(errors).toHaveLength(1);

    // Buffered remote edit and late asset are replayed after open.
    await vi.waitFor(() => {
      expect(
        fake.registered.some((r) => r.part === '/ppt/media/late.png')
      ).toBe(true);
    });
    expect(
      fake.appliedCollab
        .flat()
        .some(
          (c) =>
            !('op' in c) &&
            c.container === 'pptxShapes' &&
            c.key === '/ppt/slides/slide1.xml|9' &&
            c.value === 'remote'
        )
    ).toBe(true);

    // Remote asset deletion removes it from WASM.
    writeEntryChanges(peer, [
      { container: 'opcAssets', key: '/ppt/media/image1.png', value: null },
    ]);
    doc.import(peer.export({ mode: 'update', from: doc.oplogVersion() }));
    await vi.waitFor(() => {
      expect(fake.removed).toContain('/ppt/media/image1.png');
    });

    engine.close();
  });

  it('rolls back WASM engine state and never writes b64: to Loro when uploadAsset fails', async () => {
    const doc = new LoroDoc();
    writeEntryChanges(doc, [
      { container: 'pptxMeta', key: 'format', value: '3' },
    ]);
    const fake = makeWorker();
    const png = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0, 1]);
    fake.setNextApplyChanges([
      {
        container: 'pptxShapes',
        key: '/ppt/slides/slide1.xml|7',
        value: '<p:pic/>',
      },
      {
        container: 'opcAssets',
        key: '/ppt/media/new.png',
        value: `b64:${btoa(String.fromCharCode(...png))}`,
      },
    ]);

    const engine = await openCollaborativePresentation(doc, {
      worker: fake.worker,
      fetchAsset: async () => new Uint8Array([1]),
      uploadAsset: async () => {
        throw new Error('upload rejected');
      },
    });

    const remotes: EditResult[] = [];
    engine.onRemoteChange?.((result) => remotes.push(result));

    await expect(
      engine.apply([{ op: 'deleteShape', slide: 256, shape: 1 }])
    ).rejects.toThrow('upload rejected');

    // Loro was untouched (no b64:, no orphan shape).
    const entries = readEntries(doc);
    expect(entries.opcAssets).toEqual({});
    expect(entries.pptxShapes).toEqual({});
    // WASM had the uncommitted asset removed and the touched shape reverted.
    expect(fake.removed).toContain('/ppt/media/new.png');
    expect(fake.appliedCollab.at(-1)).toEqual(
      expect.arrayContaining([
        {
          container: 'pptxShapes',
          key: '/ppt/slides/slide1.xml|7',
          value: null,
        },
      ])
    );
    expect(remotes.length).toBeGreaterThan(0);
    expect(remotes.at(-1)?.structureChanged).toBe(true);

    engine.close();
  });

  it('forces structureChanged repaint when remote removeAsset or rollback gets an empty EditResult', async () => {
    const emptyResult: EditResult = {
      created: [],
      changedSlides: [],
      changedLayouts: [],
      structureChanged: false,
      replaced: 0,
    };
    const sha = 'e'.repeat(64);
    const doc = new LoroDoc();
    doc.getMap('pptxMeta').set('format', '3');
    doc
      .getMap('opcAssets')
      .set('/ppt/media/img.png', JSON.stringify(desc(sha, 'image/png')));
    doc.commit();

    const removed: string[] = [];
    const registered: string[] = [];
    const fake = makeWorker();
    const worker = {
      ...fake.worker,
      applyCollab: async () => emptyResult,
      apply: async () => ({
        result: emptyResult,
        history: { canUndo: false, canRedo: false },
        changes: [
          {
            container: 'opcAssets',
            key: '/ppt/media/img.png',
            value: `b64:${btoa('replacement')}`,
          },
        ],
      }),
      registerAsset: async (_key: string, part: string) => {
        registered.push(part);
      },
      removeAsset: async (_key: string, part: string) => {
        removed.push(part);
      },
    };

    const engine = await openCollaborativePresentation(doc, {
      fetchAsset: async () => new Uint8Array([0x89, 0x50, 0x4e, 0x47]),
      uploadAsset: async () => {
        throw new Error('upload rejected');
      },
      worker,
    });
    const remotes: EditResult[] = [];
    engine.onRemoteChange?.((result) => remotes.push(result));

    // Rollback after upload failure with empty applyCollab result must repaint.
    await expect(
      engine.apply([{ op: 'deleteShape', slide: 256, shape: 1 }])
    ).rejects.toThrow('upload rejected');
    expect(registered).toContain('/ppt/media/img.png');
    expect(remotes.at(-1)?.structureChanged).toBe(true);

    // Remote opcAssets deletion with empty applyCollab result must also repaint.
    remotes.length = 0;
    const remote = new LoroDoc();
    remote.import(doc.export({ mode: 'snapshot' }));
    remote.getMap('opcAssets').delete('/ppt/media/img.png');
    remote.commit();
    doc.import(remote.export({ mode: 'update' }));
    await engine.idle?.();

    expect(removed).toContain('/ppt/media/img.png');
    expect(remotes).toHaveLength(1);
    expect(remotes[0].structureChanged).toBe(true);

    engine.close();
  });

  it('serves video/audio clips via assetUrl without touching WASM and revokes on replace/cleanup', async () => {
    const shaA = 'a'.repeat(64);
    const shaB = 'b'.repeat(64);
    let current = desc(shaA, 'video/mp4');
    const revoked: string[] = [];
    const mediaBytes = vi.fn(async () => new Uint8Array([1]));

    const engine = {
      asset: (part: string) =>
        part === '/ppt/media/clip.mp4' ? current : undefined,
      assetUrl: async (d: OpcAssetDescriptor) => ({
        url: `blob:test/${d.sha256}`,
        blob: new Blob([]),
        revoke: () => {
          revoked.push(d.sha256);
        },
      }),
      mediaBytes,
    };

    await createRoot(async (dispose) => {
      const mediaUrls = createMediaUrls(engine);
      expect(
        await mediaUrls.urlOf({ kind: 'video', part: '/ppt/media/clip.mp4' })
      ).toBe(`blob:test/${shaA}`);
      expect(mediaBytes).not.toHaveBeenCalled();

      // Updating the descriptor revokes the old URL and fetches the new one.
      current = desc(shaB, 'video/mp4');
      expect(
        await mediaUrls.urlOf({ kind: 'video', part: '/ppt/media/clip.mp4' })
      ).toBe(`blob:test/${shaB}`);
      expect(revoked).toEqual([shaA]);

      dispose();
      expect(revoked).toEqual([shaA, shaB]);
    });
  });
});

describe('presentation collab session open and format gating', () => {
  function memorySnapshots(
    initial: Uint8Array | null = null
  ): SnapshotStore<Uint8Array> {
    let value = initial;
    return {
      load: async () => value,
      save: async (snapshot) => {
        value = snapshot;
      },
      delete: async () => {
        value = null;
      },
    };
  }

  function makeConnection(snapshot: Uint8Array) {
    return {
      source: {
        documentId: 'doc-1',
        status: () => SyncSourceStatus.Connected,
        listen: () => () => {},
        pushUpdate: async () => true,
        pushAwareness: () => {},
        registerPeerId: () => {},
        requestUpdatesSince: () => okAsync(new Uint8Array()),
        requestSnapshot: () => okAsync(snapshot),
        reconnect: () => {},
        cleanup: () => {},
      },
      doInitialSync: () => okAsync({ snapshot, awareness: new Uint8Array() }),
    };
  }

  function formatSnapshot(format: string): Uint8Array {
    const doc = new LoroDoc();
    doc.getMap('pptxMeta').set('format', format);
    doc.commit();
    return doc.export({ mode: 'snapshot' });
  }

  it('calls openDocument when uncached or cached below format 3, and skips it on canonical format 3 cache', async () => {
    const v3 = formatSnapshot('3');
    const openCached = vi.fn(async () => ({}));
    await createRoot(async (dispose) => {
      const session = createPresentationCollabSession({
        documentId: 'doc-1',
        canEdit: () => true,
        displayName: () => 'User',
        openDocument: openCached,
        connect: () => makeConnection(v3),
        persistence: {
          snapshots: memorySnapshots(v3),
          wal: new InMemoryWALStore(),
          makeChatter: noopChatter,
        },
      });
      await vi.waitFor(() => expect(session.state().t).toBe('ready'));
      expect(openCached).not.toHaveBeenCalled();
      dispose();
    });

    const v2Doc = new LoroDoc();
    v2Doc.getMap('pptxMeta').set('format', '2');
    v2Doc.commit();
    const v2 = v2Doc.export({ mode: 'snapshot' });
    v2Doc.getMap('pptxMeta').set('format', '3');
    v2Doc.commit();
    const migratedV3 = v2Doc.export({ mode: 'snapshot' });
    const openLegacy = vi.fn(async () => ({}));
    await createRoot(async (dispose) => {
      const session = createPresentationCollabSession({
        documentId: 'doc-1',
        canEdit: () => true,
        displayName: () => 'User',
        openDocument: openLegacy,
        connect: () => makeConnection(migratedV3),
        persistence: {
          snapshots: memorySnapshots(v2),
          wal: new InMemoryWALStore(),
          makeChatter: noopChatter,
        },
      });
      await vi.waitFor(() => expect(session.state().t).toBe('ready'));
      expect(openLegacy).toHaveBeenCalledTimes(1);
      dispose();
    });
  });

  it('surfaces actionable error messages for 409 pending and 413 too-large open failures', async () => {
    for (const [error, pattern] of [
      [
        new ThrownResultError([{ code: 'CONFLICT', message: 'busy' }]),
        /still processing/i,
      ],
      [
        new ThrownResultError([
          { code: 'HTTP_ERROR', message: 'HTTP error! status: 413' },
        ]),
        /too large/i,
      ],
    ] as const) {
      await createRoot(async (dispose) => {
        const connect = vi.fn(() => makeConnection(formatSnapshot('3')));
        const session = createPresentationCollabSession({
          documentId: 'doc-1',
          canEdit: () => true,
          displayName: () => 'User',
          openDocument: async () => {
            throw error;
          },
          connect,
          persistence: {
            snapshots: memorySnapshots(null),
            wal: new InMemoryWALStore(),
            makeChatter: noopChatter,
          },
        });
        await vi.waitFor(() => expect(session.state().t).toBe('error'));
        const current = session.state();
        expect(current.t === 'error' ? current.message : '').toMatch(pattern);
        expect(connect).not.toHaveBeenCalled();
        dispose();
      });
    }
  });
});
