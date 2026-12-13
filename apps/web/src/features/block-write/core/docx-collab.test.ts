import type {
  CollabState,
  DeltaOp,
  EditOp,
  EditResult,
  RemoteChange,
} from '@core/docx-engine/types';
import { applyToText } from '@macro-inc/collaboration/office/rich-text-delta';
import { LoroDoc, LoroText } from 'loro-crdt';
import { describe, expect, it } from 'vitest';
import { DocxCollab, type DocxEngine } from './docx-collab';
import {
  DOCX_LORO_CONTAINERS,
  readBlock,
  readCollabState,
  writeCollabState,
} from './docx-loro';

const deltaText = (delta: DeltaOp[] = []) =>
  delta.map((op) => ('insert' in op ? op.insert : '')).join('');

const RESULT_BASE: Omit<EditResult, 'changes' | 'changed'> = {
  selection: {
    anchor: { block: '', offset: 0 },
    focus: { block: '', offset: 0 },
  },
  range: {
    from: { block: '', offset: 0 },
    to: { block: '', offset: 0 },
  },
  caret: null,
  rects: [],
  story: { kind: 'body' },
  format: {
    bold: false,
    italic: false,
    underline: false,
    strike: false,
    superscript: false,
    subscript: false,
    font: null,
    size: null,
    color: null,
    highlight: null,
    style: null,
    styleName: null,
    align: null,
    list: false,
    lineSpacing: null,
    table: false,
    tracking: false,
    revision: false,
    canUndo: false,
    canRedo: false,
  },
};

/**
 * A stand-in for the engine: paragraphs as plain text, typing at a
 * selected position, and a gate that holds an edit in flight.
 */
class FakeEngine implements DocxEngine {
  texts = new Map<string, string>();
  private caret = { block: '', offset: 0 };
  gate: Promise<void> | null = null;
  /** Holds each batch of remote changes in flight until released. */
  holdRemote = false;
  private held: Array<() => void> = [];

  constructor(state: CollabState) {
    for (const b of state.blocks)
      if (b.k === 'p') this.texts.set(b.id, deltaText(b.t));
  }

  async apply(ops: EditOp[]): Promise<EditResult | null> {
    if (this.gate) await this.gate;
    const changes: EditResult['changes'] = [];
    for (const op of ops) {
      if (op.op === 'select') this.caret = { ...op.focus };
      if (op.op === 'insertText') {
        const { block, offset } = this.caret;
        const text = this.texts.get(block) ?? '';
        this.texts.set(
          block,
          text.slice(0, offset) + op.text + text.slice(offset)
        );
        const delta: DeltaOp[] = offset
          ? [{ retain: offset }, { insert: op.text }]
          : [{ insert: op.text }];
        changes.push({ t: 'text', id: block, delta });
        this.caret = { block, offset: offset + op.text.length };
      }
    }
    return { ...RESULT_BASE, changed: changes.length > 0, changes };
  }

  async applyRemote(changes: RemoteChange[]): Promise<EditResult | null> {
    if (this.holdRemote)
      await new Promise<void>((resolve) => this.held.push(resolve));
    for (const c of changes) {
      if (c.t === 'block' && c.block.k === 'p') {
        const text = deltaText(c.block.t);
        if (c.block.id === this.caret.block) {
          // Like the engine: follow the changes when they fit the text.
          let old = this.texts.get(c.block.id) ?? '';
          let offset = this.caret.offset;
          for (const d of c.deltas ?? []) {
            old = applyToText(old, d);
            offset = mapThrough(offset, d);
          }
          if (c.deltas?.length && old === text) this.caret.offset = offset;
        }
        this.texts.set(c.block.id, text);
      }
      if (c.t === 'remove') this.texts.delete(c.id);
    }
    return { ...RESULT_BASE, changed: false, changes: [] };
  }
}

/** Lets the oldest held batch of remote changes through. */
function releaseRemote(engine: FakeEngine) {
  (engine as unknown as { held: Array<() => void> }).held.shift()?.();
}

/** The engine's caret mapping: text inserted at the caret goes after it. */
function mapThrough(offset: number, delta: DeltaOp[]) {
  let index = offset;
  let at = 0;
  for (const op of delta) {
    if (at > index) break;
    if ('delete' in op) index -= Math.min(op.delete, index - at);
    else if ('retain' in op) at += op.retain;
    else {
      if (at < index) index += op.insert.length;
      at += op.insert.length;
    }
  }
  return index;
}

const STATE: CollabState = {
  parts: { '/word/document.xml': '<w:document/>' },
  types: {},
  rels: {},
  blocks: [
    {
      id: 'p1',
      k: 'p',
      p: '',
      o: 'a0',
      a: '',
      x: '',
      t: [{ insert: 'Hello world' }],
    },
  ],
};

function connect(a: LoroDoc, b: LoroDoc) {
  // Deliver each side's commits to the other, as the sync service would.
  a.subscribeLocalUpdates((update) => b.import(update));
  b.subscribeLocalUpdates((update) => a.import(update));
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

function paragraph(doc: LoroDoc, id: string): string {
  const map = doc.getMap(DOCX_LORO_CONTAINERS.blocks).get(id);
  return deltaText(readBlock(doc, id)?.t) + (map ? '' : '<missing>');
}

describe('DocxCollab', () => {
  it('keeps the typist in place when both type at one spot', async () => {
    const a = new LoroDoc();
    writeCollabState(a, STATE);
    const b = new LoroDoc();
    b.import(a.export({ mode: 'snapshot' }));
    connect(a, b);
    const ea = new FakeEngine(readCollabState(a));
    const eb = new FakeEngine(readCollabState(b));
    const ca = new DocxCollab(a, ea);
    const cb = new DocxCollab(b, eb);
    const end = { block: 'p1', offset: 11 };
    let release!: () => void;
    ea.gate = new Promise((resolve) => {
      release = resolve;
    });
    // A types a space at the end, held in flight while B types " x" there.
    const pendingA = ca.apply([
      { op: 'select', anchor: end, focus: end },
      { op: 'insertText', text: ' ' },
    ]);
    await cb.apply([
      { op: 'select', anchor: end, focus: end },
      { op: 'insertText', text: ' x' },
    ]);
    await settle();
    release();
    await pendingA;
    ea.gate = null;
    await settle();
    await ca.idle();
    // A's space goes first: right after what A typed before.
    expect(paragraph(a, 'p1')).toBe('Hello world  x');
    // A keeps typing after the space A typed, not inside B's text.
    await ca.apply([{ op: 'insertText', text: 'y' }]);
    await settle();
    await cb.idle();
    expect(paragraph(b, 'p1')).toBe('Hello world y x');
    expect(eb.texts.get('p1')).toBe('Hello world y x');
    ca.dispose();
    cb.dispose();
  });

  it('applies changes that arrive while others are applied before a local edit', async () => {
    const a = new LoroDoc();
    writeCollabState(a, STATE);
    const b = new LoroDoc();
    b.import(a.export({ mode: 'snapshot' }));
    connect(a, b);
    const ea = new FakeEngine(readCollabState(a));
    const eb = new FakeEngine(readCollabState(b));
    const ca = new DocxCollab(a, ea);
    const cb = new DocxCollab(b, eb);
    const at = (offset: number): EditOp => ({
      op: 'select',
      anchor: { block: 'p1', offset },
      focus: { block: 'p1', offset },
    });
    await ca.apply([at(11)]);
    ea.holdRemote = true;
    // B's first edit reaches A, which starts applying it (held there).
    await cb.apply([at(0), { op: 'insertText', text: 'X' }]);
    await settle();
    // A types at the end; B's second edit arrives before A's turn.
    const typed = ca.apply([{ op: 'insertText', text: '!' }]);
    await cb.apply([{ op: 'insertText', text: 'Y' }]);
    await settle();
    // A's turn starts by applying that edit (held), and a third arrives.
    releaseRemote(ea);
    await settle();
    await cb.apply([{ op: 'insertText', text: 'Z' }]);
    await settle();
    ea.holdRemote = false;
    releaseRemote(ea);
    await typed;
    await settle();
    await ca.idle();
    await cb.idle();
    // A's text went where A typed it, at the end.
    expect(paragraph(a, 'p1')).toBe('XYZHello world!');
    expect(paragraph(b, 'p1')).toBe('XYZHello world!');
    expect(ea.texts.get('p1')).toBe('XYZHello world!');
    ca.dispose();
    cb.dispose();
  });

  it('seeds and reads back the shared state', () => {
    const doc = new LoroDoc();
    writeCollabState(doc, STATE);
    expect(readCollabState(doc)).toEqual(STATE);
    const text = doc
      .getMap(DOCX_LORO_CONTAINERS.blocks)
      .get('p1') as unknown as { get: (k: string) => unknown };
    expect(text.get('t')).toBeInstanceOf(LoroText);
  });

  it('publishes local edits and applies remote ones', async () => {
    const a = new LoroDoc();
    writeCollabState(a, STATE);
    const b = new LoroDoc();
    b.import(a.export({ mode: 'snapshot' }));
    connect(a, b);
    const ea = new FakeEngine(readCollabState(a));
    const eb = new FakeEngine(readCollabState(b));
    const ca = new DocxCollab(a, ea);
    const cb = new DocxCollab(b, eb);
    await ca.apply([
      {
        op: 'select',
        anchor: { block: 'p1', offset: 5 },
        focus: { block: 'p1', offset: 5 },
      },
      { op: 'insertText', text: ',' },
    ]);
    await settle();
    await cb.idle();
    expect(paragraph(b, 'p1')).toBe('Hello, world');
    expect(eb.texts.get('p1')).toBe('Hello, world');
    ca.dispose();
    cb.dispose();
  });

  it('converges when both peers type in one paragraph at once', async () => {
    const a = new LoroDoc();
    writeCollabState(a, STATE);
    const b = new LoroDoc();
    b.import(a.export({ mode: 'snapshot' }));
    connect(a, b);
    const ea = new FakeEngine(readCollabState(a));
    const eb = new FakeEngine(readCollabState(b));
    const ca = new DocxCollab(a, ea);
    const cb = new DocxCollab(b, eb);
    // A's edit is held in flight while B's lands in both documents.
    let release!: () => void;
    ea.gate = new Promise((resolve) => {
      release = resolve;
    });
    const pendingA = ca.apply([
      {
        op: 'select',
        anchor: { block: 'p1', offset: 11 },
        focus: { block: 'p1', offset: 11 },
      },
      { op: 'insertText', text: '!' },
    ]);
    await cb.apply([
      {
        op: 'select',
        anchor: { block: 'p1', offset: 0 },
        focus: { block: 'p1', offset: 0 },
      },
      { op: 'insertText', text: '>> ' },
    ]);
    await settle();
    release();
    ea.gate = null;
    await pendingA;
    await settle();
    await ca.idle();
    await cb.idle();
    expect(paragraph(a, 'p1')).toBe('>> Hello world!');
    expect(paragraph(b, 'p1')).toBe('>> Hello world!');
    // Both engines end up with what the shared document holds.
    expect(ea.texts.get('p1')).toBe('>> Hello world!');
    expect(eb.texts.get('p1')).toBe('>> Hello world!');
    ca.dispose();
    cb.dispose();
  });

  it('typing merges into one undo step; other edits are steps of their own', async () => {
    const doc = new LoroDoc();
    writeCollabState(doc, STATE);
    const engine = new FakeEngine(readCollabState(doc));
    const collab = new DocxCollab(doc, engine);
    const at = (offset: number): EditOp => ({
      op: 'select',
      anchor: { block: 'p1', offset },
      focus: { block: 'p1', offset },
    });
    // A command (no group), then typing in two batches, then a command.
    await collab.apply([at(0), { op: 'insertText', text: '1' }]);
    await collab.apply([at(1), { op: 'insertText', text: 'a' }], 'typing');
    await collab.apply([{ op: 'insertText', text: 'b' }], 'typing');
    await collab.apply([at(14), { op: 'insertText', text: '!' }]);
    expect(paragraph(doc, 'p1')).toBe('1abHello world!');
    const steps: string[] = [];
    while (collab.undo()) {
      await settle();
      await collab.idle();
      steps.push(paragraph(doc, 'p1'));
    }
    expect(steps).toEqual(['1abHello world', '1Hello world', 'Hello world']);
    collab.dispose();
  });

  it('undo reverts this peer’s step and tells the engine', async () => {
    const doc = new LoroDoc();
    writeCollabState(doc, STATE);
    const engine = new FakeEngine(readCollabState(doc));
    const collab = new DocxCollab(doc, engine);
    await collab.apply([
      {
        op: 'select',
        anchor: { block: 'p1', offset: 0 },
        focus: { block: 'p1', offset: 0 },
      },
      { op: 'insertText', text: 'Well, ' },
    ]);
    expect(collab.canUndo()).toBe(true);
    expect(collab.undo()).toBe(true);
    await settle();
    await collab.idle();
    expect(paragraph(doc, 'p1')).toBe('Hello world');
    expect(engine.texts.get('p1')).toBe('Hello world');
    expect(applyToText('Hello world', [{ retain: 5 }, { delete: 6 }])).toBe(
      'Hello'
    );
    collab.dispose();
  });

  it('offloads inserted image b64 parts to uploadAsset and opcAssets with zero b64 in Loro', async () => {
    const doc = new LoroDoc();
    writeCollabState(doc, STATE);
    const pngBytes = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 1, 2, 3, 4]);
    const pngB64 = btoa(String.fromCharCode(...pngBytes));
    const uploaded: Array<{ bytes: Uint8Array; contentType: string }> = [];
    const descriptor = {
      blob_ref: `doc:${'a'.repeat(64)}`,
      sha256: 'a'.repeat(64),
      content_type: 'image/png',
      byte_len: pngBytes.byteLength,
    };

    const imageEngine: DocxEngine = {
      async apply() {
        return {
          ...RESULT_BASE,
          changed: true,
          changes: [
            {
              t: 'entry',
              container: DOCX_LORO_CONTAINERS.types,
              key: 'default|png',
              value: 'image/png',
            },
            {
              t: 'entry',
              container: DOCX_LORO_CONTAINERS.parts,
              key: '/word/media/image1.png',
              value: `b64:${pngB64}`,
            },
          ],
        };
      },
      async applyRemote() {
        return { ...RESULT_BASE, changed: false, changes: [] };
      },
    };

    const collab = new DocxCollab(doc, imageEngine, {
      uploadAsset: async (bytes, contentType) => {
        uploaded.push({ bytes, contentType });
        return descriptor;
      },
    });

    await collab.apply([
      {
        op: 'insertImage',
        data: `data:image/png;base64,${pngB64}`,
        description: 'diagram',
      },
    ]);

    expect(uploaded).toHaveLength(1);
    expect(uploaded[0].contentType).toBe('image/png');
    expect(uploaded[0].bytes).toEqual(pngBytes);
    // ZERO b64: in wordParts!
    expect(
      doc.getMap(DOCX_LORO_CONTAINERS.parts).get('/word/media/image1.png')
    ).toBeUndefined();
    const rawAsset = doc
      .getMap(DOCX_LORO_CONTAINERS.assets)
      .get('/word/media/image1.png');
    expect(typeof rawAsset).toBe('string');
    expect(JSON.parse(rawAsset as string)).toEqual(descriptor);
    collab.dispose();
  });

  it('hydrates remote opcAssets entries via putAsset before applyRemote and handles deletions', async () => {
    const a = new LoroDoc();
    writeCollabState(a, STATE);
    const b = new LoroDoc();
    b.import(a.export({ mode: 'snapshot' }));

    const events: string[] = [];
    const hydratedBytes = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 9, 9]);
    const descriptor = {
      blob_ref: `doc:${'b'.repeat(64)}`,
      sha256: 'b'.repeat(64),
      content_type: 'image/png',
      byte_len: hydratedBytes.byteLength,
    };

    const engineB: DocxEngine = {
      async apply() {
        return null;
      },
      async putAsset(partPath, bytes) {
        events.push(`put:${partPath}:${bytes.byteLength}`);
      },
      async deleteAsset(partPath) {
        events.push(`delete:${partPath}`);
      },
      async applyRemote() {
        events.push('applyRemote');
        return { ...RESULT_BASE, changed: false, changes: [] };
      },
    };

    const collabB = new DocxCollab(b, engineB, {
      fetchAsset: async (desc) => {
        events.push(`fetch:${desc.sha256.slice(0, 4)}`);
        return hydratedBytes;
      },
    });

    const versionBefore = a.version();
    a.getMap(DOCX_LORO_CONTAINERS.assets).set(
      '/word/media/remote.png',
      JSON.stringify(descriptor)
    );
    a.commit({ origin: 'remote-peer' });
    b.import(a.export({ mode: 'update', from: versionBefore }));
    await settle();
    await collabB.idle();

    expect(events).toEqual([
      'fetch:bbbb',
      'put:/word/media/remote.png:6',
      'applyRemote',
    ]);

    events.length = 0;
    const versionBeforeDelete = a.version();
    a.getMap(DOCX_LORO_CONTAINERS.assets).delete('/word/media/remote.png');
    a.commit({ origin: 'remote-peer' });
    b.import(a.export({ mode: 'update', from: versionBeforeDelete }));
    await settle();
    await collabB.idle();

    expect(events).toEqual(['delete:/word/media/remote.png', 'applyRemote']);
    collabB.dispose();
  });

  it('prefers override| over default| in wordTypes when resolving binary offload Content-Type (H2)', async () => {
    const doc = new LoroDoc();
    writeCollabState(doc, {
      ...STATE,
      types: {
        'default|bin': 'application/x-default-bin',
        'override|/word/embeddings/object1.bin': 'application/vnd.custom-ole',
      },
    });
    const rawBytes = new Uint8Array([0x01, 0x02, 0x03, 0x04]);
    const rawB64 = btoa(String.fromCharCode(...rawBytes));
    const seenTypes: string[] = [];

    const engine: DocxEngine = {
      async apply() {
        return {
          ...RESULT_BASE,
          changed: true,
          changes: [
            {
              t: 'entry',
              container: DOCX_LORO_CONTAINERS.parts,
              key: '/word/embeddings/object1.bin',
              value: `b64:${rawB64}`,
            },
            {
              t: 'entry',
              container: DOCX_LORO_CONTAINERS.parts,
              key: '/word/embeddings/object2.bin',
              value: `b64:${rawB64}`,
            },
          ],
        };
      },
      async applyRemote() {
        return { ...RESULT_BASE, changed: false, changes: [] };
      },
    };

    const collab = new DocxCollab(doc, engine, {
      uploadAsset: async (bytes, contentType) => {
        seenTypes.push(contentType);
        return {
          blob_ref: `doc:${'c'.repeat(64)}`,
          sha256: 'c'.repeat(64),
          content_type: contentType,
          byte_len: bytes.byteLength,
        };
      },
    });

    await collab.apply([{ op: 'insertText', text: '' }]);
    expect(seenTypes).toEqual([
      'application/vnd.custom-ole',
      'application/x-default-bin',
    ]);
    collab.dispose();
  });

  it('rolls back local WASM engine state when uploadAsset fails (H1)', async () => {
    const doc = new LoroDoc();
    writeCollabState(doc, STATE);
    const pngBytes = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 5, 6]);
    const pngB64 = btoa(String.fromCharCode(...pngBytes));
    const deletedAssets: string[] = [];
    const revertedChanges: RemoteChange[][] = [];

    const engine: DocxEngine = {
      async apply() {
        return {
          ...RESULT_BASE,
          changed: true,
          changes: [
            {
              t: 'text',
              id: 'p1',
              delta: [{ insert: '\uFFFC' }],
            },
            {
              t: 'entry',
              container: DOCX_LORO_CONTAINERS.rels,
              key: '/word/_rels/document.xml.rels|rId99',
              value: '<Relationship Id="rId99"/>',
            },
            {
              t: 'entry',
              container: DOCX_LORO_CONTAINERS.parts,
              key: '/word/media/failed.png',
              value: `b64:${pngB64}`,
            },
          ],
        };
      },
      async deleteAsset(partPath) {
        deletedAssets.push(partPath);
      },
      async applyRemote(changes) {
        revertedChanges.push(changes);
        return { ...RESULT_BASE, changed: false, changes: [] };
      },
    };

    const collab = new DocxCollab(doc, engine, {
      uploadAsset: async () => {
        throw new Error('413 Payload Too Large');
      },
    });

    await expect(
      collab.apply([
        {
          op: 'insertImage',
          data: `data:image/png;base64,${pngB64}`,
        },
      ])
    ).rejects.toThrow('413 Payload Too Large');

    // Loro stays untouched (no b64, no rel, original paragraph text)
    expect(paragraph(doc, 'p1')).toBe('Hello world');
    expect(
      doc.getMap(DOCX_LORO_CONTAINERS.parts).get('/word/media/failed.png')
    ).toBeUndefined();
    expect(
      doc.getMap(DOCX_LORO_CONTAINERS.assets).get('/word/media/failed.png')
    ).toBeUndefined();

    // Local engine was resynced back to Loro's authoritative state
    expect(deletedAssets).toEqual(['/word/media/failed.png']);
    expect(revertedChanges).toHaveLength(1);
    expect(revertedChanges[0]).toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          t: 'block',
          block: expect.objectContaining({
            id: 'p1',
            t: [{ insert: 'Hello world' }],
          }),
        }),
        {
          t: 'entry',
          container: DOCX_LORO_CONTAINERS.rels,
          key: '/word/_rels/document.xml.rels|rId99',
          value: null,
        },
      ])
    );
    collab.dispose();
  });

  it('delivers remote text edits even when a remote opcAssets fetch fails, and replays early buffered events (H4)', async () => {
    const a = new LoroDoc();
    writeCollabState(a, STATE);
    const b = new LoroDoc();
    b.import(a.export({ mode: 'snapshot' }));

    const errors: unknown[] = [];
    const appliedRemote: RemoteChange[][] = [];
    const engineB: DocxEngine = {
      async apply() {
        return null;
      },
      async putAsset() {},
      async applyRemote(changes) {
        appliedRemote.push(changes);
        return { ...RESULT_BASE, changed: false, changes: [] };
      },
    };

    // Simulate an event arriving during async open before DocxCollab subscribes.
    const buffered: Parameters<
      DocxCollab['replayBufferedEvents']
    >[0][number][] = [];
    const stopEarly = b.subscribe((batch) => buffered.push(batch));
    const v0 = a.version();
    const p1a = a.getMap(DOCX_LORO_CONTAINERS.blocks).get('p1');
    const t1a = (p1a as ReturnType<LoroDoc['getMap']>).get('t') as LoroText;
    t1a.insert(0, 'Early ');
    a.commit({ origin: 'remote-peer' });
    b.import(a.export({ mode: 'update', from: v0 }));
    stopEarly();

    const collabB = new DocxCollab(b, engineB, {
      fetchAsset: async () => {
        throw new Error('404 asset missing');
      },
      onError: (err) => errors.push(err),
    });
    collabB.replayBufferedEvents(buffered);
    await settle();
    await collabB.idle();

    expect(appliedRemote).toHaveLength(1);
    expect(appliedRemote[0]).toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          t: 'block',
          block: expect.objectContaining({
            id: 'p1',
            t: [{ insert: 'Early Hello world' }],
          }),
        }),
      ])
    );

    // Now send a batch with both a broken asset and a text edit in the same commit.
    appliedRemote.length = 0;
    const v1 = a.version();
    a.getMap(DOCX_LORO_CONTAINERS.assets).set(
      '/word/media/missing.png',
      JSON.stringify({
        blob_ref: `doc:${'d'.repeat(64)}`,
        sha256: 'd'.repeat(64),
        content_type: 'image/png',
        byte_len: 10,
      })
    );
    t1a.insert(t1a.length, '!');
    a.commit({ origin: 'remote-peer' });
    b.import(a.export({ mode: 'update', from: v1 }));
    await settle();
    await collabB.idle();

    expect(errors).toHaveLength(1);
    expect(appliedRemote).toHaveLength(1);
    expect(appliedRemote[0]).toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          t: 'block',
          block: expect.objectContaining({
            id: 'p1',
            t: [{ insert: 'Early Hello world!' }],
          }),
        }),
      ])
    );
    collabB.dispose();
  });
});
