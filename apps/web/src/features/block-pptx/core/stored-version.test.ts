import { LoroDoc } from 'loro-crdt';
import { describe, expect, it } from 'vitest';
import { recordStoredVersion, storedVersion } from './stored-version';

function peer(id: bigint) {
  const doc = new LoroDoc();
  doc.setPeerId(id);
  return doc;
}

function sync(from: LoroDoc, to: LoroDoc) {
  to.import(from.export({ mode: 'update', from: to.oplogVersion() }));
}

describe('stored version', () => {
  it('is unrecorded until someone records one', () => {
    expect(storedVersion(new LoroDoc())).toBeUndefined();
  });

  it('is the highest version any peer recorded, whatever order they merge in', () => {
    const alice = peer(1n);
    const bob = peer(2n);
    recordStoredVersion(alice, 7);
    recordStoredVersion(bob, 5);
    sync(alice, bob);
    sync(bob, alice);

    expect(storedVersion(alice)).toBe(7);
    expect(storedVersion(bob)).toBe(7);
  });

  it('never goes back to an older version', () => {
    const doc = peer(1n);
    recordStoredVersion(doc, 4);
    recordStoredVersion(doc, 3);

    expect(storedVersion(doc)).toBe(4);
  });
});
