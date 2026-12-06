/**
 * MACRO-7957 proof of concept: a text body as one Loro rich text, in the
 * shape `pptx_engine::collab::text_body` reads and writes (characters with
 * one mark per run property, `\n` ending each paragraph with its `p`/`e`
 * marks). Two people editing the same body at once both keep their edits.
 */
import { LoroDoc, LoroText } from 'loro-crdt';
import { describe, expect, it } from 'vitest';

const RUN = { 'ra:lang': 'en-US', 'ra:sz': '2800' };
const END = { e: '<a:endParaRPr lang="en-US"/>' };

/** Every peer reads and writes marks the same way: none grows over typing. */
function peer(id: bigint) {
  const doc = new LoroDoc();
  doc.setPeerId(id);
  doc.configDefaultTextStyle({ expand: 'none' });
  return doc;
}

/** The text bodies live in one map, keyed `slidePart|shapeKey|spId`. */
const KEY = '/ppt/slides/slide1.xml|2|2';

function body(doc: LoroDoc): LoroText {
  const map = doc.getMap('pptxText');
  const text = map.get(KEY);
  if (text instanceof LoroText) return text;
  return map.setContainer(KEY, new LoroText());
}

function sync(a: LoroDoc, b: LoroDoc) {
  a.import(b.export({ mode: 'update', from: a.oplogVersion() }));
  b.import(a.export({ mode: 'update', from: b.oplogVersion() }));
}

describe('a text body as rich text', () => {
  it('merges typing, Enter and formatting made at once in one box', () => {
    const alice = peer(1n);
    const bob = peer(2n);
    body(alice).applyDelta([
      { insert: 'Quarterly results', attributes: RUN },
      { insert: '\n', attributes: END },
    ]);
    alice.commit();
    sync(alice, bob);

    // Alice types inside "results"; Bob presses Enter after "Quarterly" and
    // bolds "Quarterly"; neither has seen the other's edit.
    body(alice).applyDelta([
      { retain: 10 },
      { insert: 'strong ', attributes: RUN },
    ]);
    alice.commit();
    body(bob).applyDelta([
      { retain: 9, attributes: { 'ra:b': '1' } },
      { insert: '\n', attributes: END },
    ]);
    bob.commit();
    sync(alice, bob);

    expect(body(alice).toDelta()).toEqual(body(bob).toDelta());
    expect(body(alice).toString()).toBe('Quarterly\n strong results\n');
    expect(body(alice).toDelta()).toEqual([
      { insert: 'Quarterly', attributes: { ...RUN, 'ra:b': '1' } },
      { insert: '\n', attributes: END },
      { insert: ' strong results', attributes: RUN },
      { insert: '\n', attributes: END },
    ]);
  });

  it('keeps both colours when two people format overlapping text differently', () => {
    const alice = peer(1n);
    const bob = peer(2n);
    body(alice).applyDelta([
      { insert: 'Revenue up', attributes: RUN },
      { insert: '\n', attributes: END },
    ]);
    alice.commit();
    sync(alice, bob);
    body(alice).applyDelta([{ retain: 7, attributes: { 'ra:b': '1' } }]);
    alice.commit();
    const red = '<a:solidFill><a:srgbClr val="FF0000"/></a:solidFill>';
    body(bob).applyDelta([
      { retain: 3 },
      { retain: 7, attributes: { 'r:solidFill': red } },
    ]);
    bob.commit();
    sync(alice, bob);
    expect(body(alice).toDelta()).toEqual([
      { insert: 'Rev', attributes: { ...RUN, 'ra:b': '1' } },
      {
        insert: 'enue',
        attributes: { ...RUN, 'ra:b': '1', 'r:solidFill': red },
      },
      { insert: ' up', attributes: { ...RUN, 'r:solidFill': red } },
      { insert: '\n', attributes: END },
    ]);
  });

  it('undoes only my own typing, not what someone typed beside it', async () => {
    const { UndoManager } = await import('loro-crdt');
    const alice = peer(1n);
    const bob = peer(2n);
    body(alice).applyDelta([
      { insert: 'Plan', attributes: RUN },
      { insert: '\n', attributes: END },
    ]);
    alice.commit();
    sync(alice, bob);
    const undo = new UndoManager(alice, { mergeInterval: 0 });
    body(alice).applyDelta([{ retain: 4 }, { insert: ' A', attributes: RUN }]);
    alice.commit();
    body(bob).applyDelta([{ insert: 'B ', attributes: RUN }]);
    bob.commit();
    sync(alice, bob);
    expect(body(alice).toString()).toBe('B Plan A\n');
    undo.undo();
    expect(body(alice).toString()).toBe('B Plan\n');
  });
});
