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
  it("takes the split's newest answering view back to its list", () => {
    const returns = createListReturns();
    const outer = vi.fn();
    const nested = vi.fn();
    const [outerOpen, setOuterOpen] = createSignal(true);
    const [nestedOpen, setNestedOpen] = createSignal(true);
    returns.register('left', () => (outerOpen() ? outer : undefined));
    const unregister = returns.register('left', () =>
      nestedOpen() ? nested : undefined
    );
    const right = vi.fn();
    returns.register('right', () => right);

    expect(returns.returnToList('left')).toBe(true);
    expect(nested).toHaveBeenCalledOnce();
    expect(outer).not.toHaveBeenCalled();

    // A nested shell with nothing to leave leaves the answer to the view around it.
    setNestedOpen(false);
    expect(returns.returnToList('left')).toBe(true);
    expect(outer).toHaveBeenCalledOnce();

    // At its list the view has nothing to leave.
    setOuterOpen(false);
    expect(returns.returnToList('left')).toBe(false);

    unregister();
    setOuterOpen(true);
    expect(returns.returnToList('left')).toBe(true);
    expect(outer).toHaveBeenCalledTimes(2);
    expect(right).not.toHaveBeenCalled();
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
