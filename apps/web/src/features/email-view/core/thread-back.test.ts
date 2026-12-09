import { describe, expect, it } from 'vitest';
import { threadBackStepsThroughHistory } from './thread-back';

describe('threadBackStepsThroughHistory', () => {
  it.each(['search', 'home', 'documents', 'tasks', 'channels'])(
    'steps back to %s',
    (id) => {
      expect(threadBackStepsThroughHistory({ type: 'component', id })).toBe(
        true
      );
    }
  );

  it('opens the Mail list after a thread reached from Mail', () => {
    expect(
      threadBackStepsThroughHistory({ type: 'component', id: 'mail' })
    ).toBe(false);
  });

  it('opens the Mail list when nothing came before the thread', () => {
    expect(threadBackStepsThroughHistory(null)).toBe(false);
  });
});
