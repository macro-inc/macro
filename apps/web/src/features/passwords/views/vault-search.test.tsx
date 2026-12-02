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
import { afterEach, expect, it } from 'vitest';
import { VaultSearch } from './vault-search';

afterEach(() => setActiveScope('global'));

it('focuses the header search on Ctrl/Cmd+F, as the other list views do', async () => {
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

  const modifier = IS_MAC ? { metaKey: true } : { ctrlKey: true };
  fireEvent.keyDown(split, { key: 'f', ...modifier });
  fireEvent.keyUp(split, { key: 'f', ...modifier });
  await Promise.resolve();

  expect(document.activeElement).toBe(
    view.getByRole('searchbox', { name: 'Search passwords' })
  );
});
