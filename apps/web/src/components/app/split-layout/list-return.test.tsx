import { render } from '@solidjs/testing-library';
import { createRoot, createSignal, Show } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import {
  SplitLayoutContext,
  SplitPanelContext,
  type SplitPanelContextType,
} from './context';
import type { SplitManager } from './layoutManager';
import { createListReturns, useListReturn } from './list-return';

describe('createListReturns', () => {
  it("takes the split's latest view back to its list, and only while it shows an item", () => {
    const returns = createListReturns();
    const first = vi.fn();
    const second = vi.fn();
    const [open, setOpen] = createSignal(true);
    returns.register('left', () => first);
    const unregister = returns.register('left', () =>
      open() ? second : undefined
    );
    returns.register('right', () => first);

    expect(returns.returnToList('left')).toBe(true);
    expect(second).toHaveBeenCalledOnce();
    expect(first).not.toHaveBeenCalled();

    // At its list the view has nothing to leave; an earlier view does not answer.
    setOpen(false);
    expect(returns.returnToList('left')).toBe(false);
    expect(first).not.toHaveBeenCalled();

    unregister();
    expect(returns.returnToList('left')).toBe(true);
    expect(first).toHaveBeenCalledOnce();
    expect(returns.returnToList('elsewhere')).toBe(false);
  });

  it('reports a failed Back without throwing', async () => {
    const returns = createListReturns();
    const back = vi.fn(async () => {
      throw new Error('refused');
    });
    returns.register('split', () => back);
    expect(returns.returnToList('split')).toBe(true);
    await Promise.resolve();
    expect(back).toHaveBeenCalledOnce();
  });
});

describe('useListReturn', () => {
  function Host(props: {
    returns: ReturnType<typeof createListReturns>;
    inlinePreview?: boolean;
    back: () => void;
  }) {
    return (
      <SplitLayoutContext.Provider
        value={{ manager: { listReturns: props.returns } as SplitManager }}
      >
        <SplitPanelContext.Provider
          value={
            {
              handle: { id: 'split' },
              isInlinePreview: props.inlinePreview,
            } as unknown as SplitPanelContextType
          }
        >
          {(() => {
            useListReturn(() => props.back);
            return null;
          })()}
        </SplitPanelContext.Provider>
      </SplitLayoutContext.Provider>
    );
  }

  it('registers for the split while mounted', () => {
    const returns = createListReturns();
    const back = vi.fn();
    const [mounted, setMounted] = createSignal(true);
    render(() => (
      <Show when={mounted()}>
        <Host returns={returns} back={back} />
      </Show>
    ));
    expect(returns.returnToList('split')).toBe(true);
    expect(back).toHaveBeenCalledOnce();

    setMounted(false);
    expect(returns.returnToList('split')).toBe(false);
  });

  it('registers nothing for an inline preview or outside a split layout', () => {
    const returns = createListReturns();
    const back = vi.fn();
    render(() => <Host returns={returns} back={back} inlinePreview />);
    createRoot((dispose) => {
      useListReturn(() => back);
      dispose();
    });
    expect(returns.returnToList('split')).toBe(false);
    expect(back).not.toHaveBeenCalled();
  });
});
