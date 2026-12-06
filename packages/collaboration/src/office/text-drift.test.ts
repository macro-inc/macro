import { describe, expect, it } from 'vitest';
import { applyToText, type DeltaOp } from './rich-text-delta';
import { TextDrift } from './text-drift';

const changes = (id: string, ...deltas: DeltaOp[][]) => new Map([[id, deltas]]);

describe('TextDrift', () => {
  it('hands remote changes made between edits to the engine as made', () => {
    const drift = new TextDrift();
    drift.remote(
      changes('p1', [{ insert: 'a' }], [{ retain: 1 }, { insert: 'b' }])
    );
    expect(drift.take()).toEqual(
      changes('p1', [{ insert: 'a' }], [{ retain: 1 }, { insert: 'b' }])
    );
    expect(drift.take()).toEqual(new Map());
  });

  it('rebases a local edit past remote typing seen while it ran, and both copies converge', () => {
    const shared = 'Hello world';
    const drift = new TextDrift();
    drift.begin();
    // Someone types at the start while this peer's engine adds "!" at the end.
    const remote: DeltaOp[] = [{ insert: 'Oh ' }];
    drift.remote(changes('p1', remote));
    const seen = drift.finish();
    const mine: DeltaOp[] = [{ retain: 11 }, { insert: '!' }];
    const written = TextDrift.rebase(mine, seen.get('p1'));
    drift.settle(seen, new Map([['p1', mine]]));
    // The shared text gets the remote change, then this peer's rebased edit;
    // the engine has its own edit and gets the remote change as drift.
    const sharedText = applyToText(applyToText(shared, remote), written);
    const engineText = (drift.take().get('p1') ?? []).reduce(
      (text, d) => applyToText(text, d),
      applyToText(shared, mine)
    );
    expect(sharedText).toBe('Oh Hello world!');
    expect(engineText).toBe(sharedText);
  });

  it("puts this peer's text first where both inserted at one spot", () => {
    const drift = new TextDrift();
    drift.begin();
    const remote: DeltaOp[] = [{ retain: 5 }, { insert: 'R' }];
    drift.remote(changes('p1', remote));
    const seen = drift.finish();
    const mine: DeltaOp[] = [{ retain: 5 }, { insert: 'L' }];
    const written = TextDrift.rebase(mine, seen.get('p1'));
    drift.settle(seen, new Map([['p1', mine]]));
    const sharedText = applyToText(applyToText('Hello', remote), written);
    const engineText = (drift.take().get('p1') ?? []).reduce(
      (text, d) => applyToText(text, d),
      applyToText('Hello', mine)
    );
    expect(sharedText).toBe('HelloLR');
    expect(engineText).toBe(sharedText);
  });

  it('applies changes seen during a failed edit as made', () => {
    const drift = new TextDrift();
    drift.begin();
    drift.remote(changes('p1', [{ insert: 'x' }]));
    drift.abort();
    expect(drift.take()).toEqual(changes('p1', [{ insert: 'x' }]));
  });
});
