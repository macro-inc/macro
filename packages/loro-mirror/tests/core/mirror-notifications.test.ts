import { LoroDoc, LoroMap, LoroText, UndoManager } from 'loro-crdt';
import { describe, expect, it, vi } from 'vitest';
import { Mirror } from '../../src/core/mirror';
import { schema } from '../../src/schema';

const documentSchema = schema({
  nodes: schema.LoroList(schema.LoroMap({ text: schema.LoroText() })),
});
const flush = () => new Promise<void>((resolve) => queueMicrotask(resolve));

describe('batched document notifications', () => {
  it('rebuilds once for bulk local changes, undo, redo and remote imports', async () => {
    const doc = new LoroDoc();
    const list = doc.getList('nodes');
    const texts = Array.from({ length: 100 }, (_, i) => {
      const text = list
        .insertContainer(i, new LoroMap())
        .setContainer('text', new LoroText());
      text.insert(0, `paragraph ${i}`);
      return text;
    });
    doc.commit();
    const mirror = new Mirror({ doc, schema: documentSchema });
    const undo = new UndoManager(doc, { mergeInterval: 0 });
    const notify = vi.fn();
    mirror.subscribe(notify);
    const serialize = vi.spyOn(doc, 'toJSON');
    const check = async () => {
      await flush();
      expect(notify).toHaveBeenCalledTimes(1);
      expect(serialize).toHaveBeenCalledTimes(1);
      expect(mirror.getState()).toEqual(doc.toJSON());
      notify.mockClear();
      serialize.mockClear();
    };
    try {
      for (const text of texts) text.insert(0, 'edit ');
      doc.commit();
      await check();
      undo.undo();
      await check();
      undo.redo();
      await check();
      const remote = doc.fork();
      const version = remote.version();
      for (let i = 0; i < 100; i++) {
        const node = remote.getList('nodes').get(i) as LoroMap;
        (node.get('text') as LoroText).insert(0, 'remote ');
      }
      remote.commit();
      doc.import(remote.export({ mode: 'update', from: version }));
      await check();
      remote.free();
    } finally {
      serialize.mockRestore();
      mirror.dispose();
      undo.free();
      doc.free();
    }
  });
});

describe('held remote reads', () => {
  const textOf = (state: unknown, index: number) =>
    (state as { nodes: { text: string }[] }).nodes[index]?.text;

  it('reads remote changes once on release, and before any read or write', async () => {
    const doc = new LoroDoc();
    const list = doc.getList('nodes');
    for (let i = 0; i < 2; i++) {
      list
        .insertContainer(i, new LoroMap())
        .setContainer('text', new LoroText())
        .insert(0, `paragraph ${i}`);
    }
    doc.commit();
    const mirror = new Mirror({ doc, schema: documentSchema });
    const notify = vi.fn();
    mirror.subscribe(notify);
    const serialize = vi.spyOn(doc, 'toJSON');
    const remote = doc.fork();
    const importRemoteEdit = (index: number, text: string) => {
      const version = remote.version();
      (
        (remote.getList('nodes').get(index) as LoroMap).get('text') as LoroText
      ).insert(0, text);
      remote.commit();
      doc.import(remote.export({ mode: 'update', from: version }));
    };
    try {
      mirror.holdRemoteReads(true);
      for (let i = 0; i < 5; i++) importRemoteEdit(0, 'remote ');
      await flush();
      // The doc has every change; the mirror has not read it.
      expect(notify).not.toHaveBeenCalled();
      expect(serialize).not.toHaveBeenCalled();

      mirror.holdRemoteReads(false);
      expect(notify).toHaveBeenCalledTimes(1);
      expect(serialize).toHaveBeenCalledTimes(1);
      expect(mirror.getState()).toEqual(doc.toJSON());

      // Held again: a local write diffs against the doc as it is, so it keeps
      // the remote edit it never notified.
      mirror.holdRemoteReads(true);
      importRemoteEdit(0, 'later ');
      await flush();
      mirror.setState((draft) => {
        (draft as { nodes: { text: string }[] }).nodes[1]!.text = 'local';
      });
      expect(textOf(doc.toJSON(), 0)).toMatch(/^later remote/);
      expect(textOf(doc.toJSON(), 1)).toBe('local');
      expect(mirror.getState()).toEqual(doc.toJSON());
    } finally {
      serialize.mockRestore();
      remote.free();
      mirror.dispose();
      doc.free();
    }
  });
});
