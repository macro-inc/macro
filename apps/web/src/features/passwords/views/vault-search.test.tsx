import {
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import { IS_MAC } from '@core/constant/isMac';
import {
  attachGlobalDOMScope,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import { setActiveScope } from '@core/hotkey/state';
import { fireEvent, render } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';

const [placement, setPlacement] = createSignal<'inline' | 'replace'>('inline');
vi.mock('@app/components/view-shell', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@app/components/view-shell')>()),
  useViewShell: () => ({ detail: { placement } }),
}));

import { VaultSearch } from './vault-search';

afterEach(() => {
  setActiveScope('global');
  setPlacement('inline');
});

function setup() {
  const [search, setSearch] = createSignal('');
  let split!: HTMLDivElement;
  function Harness() {
    useHotKeyRoot();
    const [attachSplit, scopeId] = useHotkeyDOMScope('passwords-split');
    const panel = {
      isPanelActive: () => true,
      splitHotkeyScope: scopeId,
    } as unknown as SplitPanelContextType;
    return (
      <div ref={(element) => attachGlobalDOMScope(element)}>
        <div
          ref={(element) => {
            split = element;
            attachSplit(element);
          }}
          tabIndex={-1}
        >
          <SplitPanelContext.Provider value={panel}>
            <VaultSearch value={search()} onValueChange={setSearch} />
          </SplitPanelContext.Provider>
        </div>
      </div>
    );
  }
  const view = render(() => <Harness />);
  split.focus();
  return {
    field: () => view.queryByRole('searchbox', { name: 'Search passwords' }),
    press: async () => {
      const modifier = IS_MAC ? { metaKey: true } : { ctrlKey: true };
      fireEvent.keyDown(split, { key: 'f', ...modifier });
      fireEvent.keyUp(split, { key: 'f', ...modifier });
      await Promise.resolve();
    },
  };
}

it('focuses the header search on Ctrl/Cmd+F, as the other list views do', async () => {
  const { field, press } = setup();

  await press();

  expect(document.activeElement).toBe(field());
});

it('leaves Ctrl/Cmd+F alone while an open item covers the list', async () => {
  setPlacement('replace');
  const { field, press } = setup();

  await press();

  expect(field()).toBeNull();
});
