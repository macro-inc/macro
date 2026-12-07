import { setHotkeyRoot } from '@app/signal/hotkeyRoot';
import {
  attachGlobalDOMScope,
  registerHotkey,
  useHotKeyRoot,
} from '@core/hotkey/hotkeys';
import { setActiveScope } from '@core/hotkey/state';
import { TOKENS } from '@core/hotkey/tokens';
import { MemoryRouter, Route } from '@solidjs/router';
import { cleanup, render } from '@solidjs/testing-library';
import { Show } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';

vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => ({}),
}));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: false, loading: false }),
}));
vi.mock('@app/features/agents-view/primitives/open-composer', () => ({}));
vi.mock('@app/features/block-agent/context/pending-session', () => ({}));
vi.mock('@app/features/block-agent/ui/AgentInput', () => ({}));
vi.mock(
  '@app/features/block-spreadsheet/primitives/use-spreadsheet-access',
  () => ({ useSpreadsheetAccess: () => () => false })
);
vi.mock(
  '@app/features/block-spreadsheet/queries/create-spreadsheet',
  () => ({})
);
vi.mock('@app/features/block-ai/queries/create-ai', () => ({}));
vi.mock('@app/features/block-psd/queries/create-psd', () => ({}));
vi.mock('@app/features/block-fig/queries/create-fig', () => ({}));
vi.mock('@app/features/block-pptx/queries/create-presentation', () => ({}));
vi.mock('@app/features/block-spreadsheet/queries/spreadsheet-access', () => ({
  isSpreadsheetEnabledForCurrentUser: () => false,
}));
vi.mock('@app/features/email-compose/core/constants', () => ({}));
vi.mock('@app/features/reminders/reminder-composer', () => ({}));
vi.mock('@block-md/observability', () => ({}));
vi.mock('@channel/CreateChannelModal', () => ({}));
vi.mock('@core/component/AI/component/input/ChatInput', () => ({}));
vi.mock('@core/component/EntityIcon', () => ({
  getIconConfig: () => ({ icon: () => null, foreground: 'text-ink' }),
}));
vi.mock('@core/util/create', () => ({}));
vi.mock('@macro-inc/lexical-core/markdown-golden', () => ({}));
vi.mock('./mobile/MobileCreateSheet', () => ({}));
vi.mock('./DetailsLauncher', () => ({}));
vi.mock('./CarouselLauncher', () => ({}));

import { CreateContextProvider } from './context/create-context';
import {
  CREATE_CHORD_WINDOW_MS,
  createMenuOpen,
  LauncherShell,
  openCreateMenuFromShortcut,
  setCreateMenuOpen,
} from './Launcher';
import type { CreatableBlock } from './types';

afterEach(() => {
  cleanup();
  setCreateMenuOpen(false, false);
  setActiveScope('global');
});

function press(key: string, repeat = false) {
  const target = document.activeElement ?? document.body;
  target.dispatchEvent(
    new KeyboardEvent('keydown', { key, repeat, bubbles: true })
  );
  target.dispatchEvent(new KeyboardEvent('keyup', { key, bubbles: true }));
}

function type(key: string) {
  press(key);
  const input = document.activeElement;
  if (input instanceof HTMLInputElement) {
    input.value += key;
    input.dispatchEvent(new InputEvent('input', { bubbles: true }));
  }
}

async function openWithC() {
  return openLauncher(() => press('c'));
}

async function openLauncher(open: () => void) {
  const createEmail = vi.fn(() => {
    setCreateMenuOpen(false);
    return true;
  });
  const blocks: CreatableBlock[] = [
    {
      id: 'Email',
      label: 'Email',
      blockName: 'email',
      hotkeyToken: TOKENS.create.email,
      hotkey: 'e',
      description: 'Create email',
      keyDownHandler: createEmail,
    },
  ];
  function Harness() {
    setHotkeyRoot(useHotKeyRoot());
    // The global `c` shortcut, as GlobalHotkeys registers it.
    registerHotkey({
      hotkey: 'c',
      scopeId: 'global',
      description: 'Create',
      keyDownHandler: () => {
        openCreateMenuFromShortcut();
        return true;
      },
    });
    return (
      <div ref={(element) => attachGlobalDOMScope(element)}>
        <div tabIndex={0} data-testid="page" />
        <Show when={createMenuOpen()}>
          <LauncherShell
            blocks={blocks}
            onClose={() => setCreateMenuOpen(false)}
          >
            {() => null}
          </LauncherShell>
        </Show>
      </div>
    );
  }
  const view = render(() => (
    <CreateContextProvider focusedPaneId={() => undefined}>
      <MemoryRouter>
        <Route path="/" component={Harness} />
      </MemoryRouter>
    </CreateContextProvider>
  ));
  view.getByTestId('page').focus();
  open();
  expect(createMenuOpen()).toBe(true);
  // The launcher focuses its search box (search mode is the default).
  await vi.waitFor(() =>
    expect(document.activeElement).toBeInstanceOf(HTMLInputElement)
  );
  return { createEmail };
}

it('runs a create shortcut pressed right after c, even in search mode', async () => {
  const { createEmail } = await openWithC();
  type('e');
  expect(createEmail).toHaveBeenCalledOnce();
  expect(createMenuOpen()).toBe(false);
});

it('types into the search box when the key comes after a pause', async () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  try {
    const { createEmail } = await openWithC();
    vi.advanceTimersByTime(CREATE_CHORD_WINDOW_MS);
    type('e');
    expect(createEmail).not.toHaveBeenCalled();
    expect(createMenuOpen()).toBe(true);
    const input = document.activeElement;
    expect(input instanceof HTMLInputElement && input.value).toBe('e');
  } finally {
    vi.useRealTimers();
  }
});

it('keeps typing into the search box after the first key', async () => {
  const { createEmail } = await openWithC();
  type('x');
  type('e');
  expect(createEmail).not.toHaveBeenCalled();
  expect(createMenuOpen()).toBe(true);
  const input = document.activeElement;
  expect(input instanceof HTMLInputElement && input.value).toBe('xe');
});

it('types into the search box when the menu was not opened with c', async () => {
  const { createEmail } = await openLauncher(() => setCreateMenuOpen(true));
  type('e');
  expect(createEmail).not.toHaveBeenCalled();
  expect(createMenuOpen()).toBe(true);
  const input = document.activeElement;
  expect(input instanceof HTMLInputElement && input.value).toBe('e');
});

it('runs the chord again after a menu closed without a key', async () => {
  const { createEmail } = await openWithC();
  setCreateMenuOpen(false, false);
  press('c');
  expect(createMenuOpen()).toBe(true);
  await vi.waitFor(() =>
    expect(document.activeElement).toBeInstanceOf(HTMLInputElement)
  );
  type('e');
  expect(createEmail).toHaveBeenCalledOnce();
});

it('does not treat an auto-repeated key as the chord', async () => {
  const { createEmail } = await openWithC();
  press('e', true);
  expect(createEmail).not.toHaveBeenCalled();
  expect(createMenuOpen()).toBe(true);
});
