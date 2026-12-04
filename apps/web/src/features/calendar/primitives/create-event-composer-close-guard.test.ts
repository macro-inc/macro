import { createEffect, createRoot } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { createEventComposerCloseGuard } from './create-event-composer-close-guard';

describe('createEventComposerCloseGuard', () => {
  it('lets an effect follow unsaved changes through edit, save and close', async () => {
    const seen: boolean[] = [];
    const guard = createEventComposerCloseGuard({
      confirmDiscard: async () => true,
    });
    const dispose = createRoot((dispose) => {
      createEffect(() => seen.push(guard.needsConfirmation()));
      return dispose;
    });
    await Promise.resolve();
    guard.setDirty(true);
    guard.markSaved();
    dispose();
    expect(seen).toEqual([false, true, false]);

    const closing = createEventComposerCloseGuard({
      confirmDiscard: async () => true,
    });
    closing.setDirty(true);
    const closed: boolean[] = [];
    const disposeClosing = createRoot((dispose) => {
      createEffect(() => closed.push(closing.needsConfirmation()));
      return dispose;
    });
    await Promise.resolve();
    closing.completeClose(() => {});
    disposeClosing();
    expect(closed).toEqual([true, false]);
  });
});
