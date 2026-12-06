import { fireEvent, render, screen } from '@solidjs/testing-library';
import { describe, expect, it, vi } from 'vitest';
import {
  UnifiedModelSelectorRoot,
  type UnifiedModelSelectorState,
} from '../../components/unified-model-selector/root';
import { DesktopModelSelector } from './desktop-model-selector';

/**
 * Selector state whose reads are recorded once unmounting starts. The
 * Agents view gives the selector a `mergeProps` over its composer's state, so
 * a read there re-runs the composer's memos; one read while the composer is
 * being disposed re-ran a memo mid-disposal and the disposal threw, leaving
 * the Agents page on its composer instead of the DM being opened.
 */
function watchedState(onFocusScopeChange: (active: boolean) => void) {
  const readsWhileUnmounting: string[] = [];
  let unmounting = false;
  const state: UnifiedModelSelectorState = {
    model: 'chat-default',
    models: [{ id: 'chat-default', label: 'Chat Default' }],
    suggestedModels: [],
    onModel: () => true,
    onEffort: () => {},
    onSpeed: () => {},
    onFocusScopeChange,
  };
  const watched = new Proxy(state, {
    get(target, key, receiver) {
      if (unmounting) readsWhileUnmounting.push(String(key));
      return Reflect.get(target, key, receiver);
    },
  });
  return {
    state: watched,
    readsWhileUnmounting,
    startUnmounting: () => {
      unmounting = true;
    },
  };
}

describe('DesktopModelSelector', () => {
  it('reads nothing from its state while it unmounts, when it was never opened', () => {
    const focusScope = vi.fn();
    const watched = watchedState(focusScope);
    const view = render(() => (
      <UnifiedModelSelectorRoot state={watched.state}>
        <DesktopModelSelector />
      </UnifiedModelSelectorRoot>
    ));

    watched.startUnmounting();
    view.unmount();

    expect(watched.readsWhileUnmounting).toEqual([]);
    expect(focusScope).not.toHaveBeenCalled();
  });

  it('releases the focus scope it took on opening with the callback it took it with', () => {
    const focusScope = vi.fn();
    const watched = watchedState(focusScope);
    const view = render(() => (
      <UnifiedModelSelectorRoot state={watched.state}>
        <DesktopModelSelector />
      </UnifiedModelSelectorRoot>
    ));
    fireEvent.click(screen.getByRole('button'));
    expect(focusScope).toHaveBeenLastCalledWith(true);

    watched.startUnmounting();
    view.unmount();

    expect(watched.readsWhileUnmounting).not.toContain('onFocusScopeChange');
    expect(focusScope).toHaveBeenLastCalledWith(false);
  });
});
