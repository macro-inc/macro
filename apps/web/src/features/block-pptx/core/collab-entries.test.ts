import type { CollabEntries, TextEntry } from '@core/pptx-engine/types';
import { LoroDoc } from 'loro-crdt';
import { describe, expect, it } from 'vitest';
import {
  changesFromEvent,
  collectTouched,
  currentChanges,
  emptyTouched,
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
});
