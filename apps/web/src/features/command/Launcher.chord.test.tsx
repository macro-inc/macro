import { CREATE_MENU_COMMAND_SCOPE } from '@app/constants/hotkeys';
import { setHotkeyRoot } from '@app/signal/hotkeyRoot';
import {
  attachGlobalDOMScope,
  registerHotkey,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import { setActiveScope } from '@core/hotkey/state';
import { TOKENS } from '@core/hotkey/tokens';
import { MemoryRouter, Route } from '@solidjs/router';
import { cleanup, render } from '@solidjs/testing-library';
import { createSignal, Show } from 'solid-js';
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
import { useCreateMenuCommands } from './create-menu-commands';
import { createMenuOpen, LauncherShell, setCreateMenuOpen } from './Launcher';
import type { CreatableBlock } from './types';

afterEach(() => {
  cleanup();
  setCreateMenuOpen(false, false);
  setActiveScope('global');
});

/** Returns false when a handler cancelled the key. */
function keyDown(key: string, shiftKey = false) {
  const target = document.activeElement ?? document.body;
  return target.dispatchEvent(
    new KeyboardEvent('keydown', {
      key,
      shiftKey,
      bubbles: true,
      cancelable: true,
    })
  );
}

function keyUp(key: string, shiftKey = false) {
  const target = document.activeElement ?? document.body;
  target.dispatchEvent(
    new KeyboardEvent('keyup', { key, shiftKey, bubbles: true })
  );
}

function press(key: string, shiftKey = false) {
  keyDown(key, shiftKey);
  keyUp(key, shiftKey);
}

function type(key: string, shiftKey = false) {
  const typed = keyDown(key, shiftKey);
  keyUp(key, shiftKey);
  const input = document.activeElement;
  if (typed && input instanceof HTMLInputElement) {
    input.value += key;
    input.dispatchEvent(new InputEvent('input', { bubbles: true }));
  }
}

function renderHarness() {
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
      altHotkeyToken: TOKENS.create.emailNewSplit,
      hotkey: 'e',
      description: 'Create email',
      keyDownHandler: createEmail,
    },
  ];
  // The launcher layout is loaded lazily; until it mounts, keys after `c`
  // reach the `c` shortcut's command scope.
  const [layoutLoaded, setLayoutLoaded] = createSignal(true);
  const markDone = vi.fn();
  const goTo = vi.fn();
  function Harness() {
    setHotkeyRoot(useHotKeyRoot());
    // The global `c` shortcut and its command scope, as GlobalHotkeys
    // registers them.
    registerHotkey({
      hotkey: 'c',
      scopeId: 'global',
      description: 'Create',
      keyDownHandler: () => {
        setCreateMenuOpen((prev) => !prev);
        return true;
      },
      activateCommandScopeId: CREATE_MENU_COMMAND_SCOPE,
    });
    registerHotkey({
      hotkey: 'g',
      scopeId: 'global',
      description: 'Go to',
      keyDownHandler: () => {
        goTo();
        return true;
      },
    });
    useCreateMenuCommands(blocks);
    // The view the menu opens over, with a letter of its own (lists mark the
    // focused item done with `e`).
    const [attachPageScope, pageScope] = useHotkeyDOMScope('page');
    registerHotkey({
      hotkey: 'e',
      scopeId: pageScope,
      description: 'Mark done',
      keyDownHandler: () => {
        markDone();
        return true;
      },
    });
    return (
      <div ref={(element) => attachGlobalDOMScope(element)}>
        <div tabIndex={0} data-testid="page" ref={attachPageScope} />
        <Show when={createMenuOpen()}>
          {/* The dialog the menu opens in focuses itself while the layout loads. */}
          <div tabIndex={-1} data-testid="dialog">
            <Show when={layoutLoaded()}>
              <LauncherShell
                blocks={blocks}
                onClose={() => setCreateMenuOpen(false)}
              >
                {() => null}
              </LauncherShell>
            </Show>
          </div>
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
  return {
    createEmail,
    goTo,
    markDone,
    page: view.getByTestId('page'),
    dialog: () => view.getByTestId('dialog'),
    setLayoutLoaded,
  };
}

async function openWithC() {
  const harness = renderHarness();
  harness.page.focus();
  press('c');
  expect(createMenuOpen()).toBe(true);
  // The launcher focuses its search box (search mode is the default).
  await vi.waitFor(() =>
    expect(document.activeElement).toBeInstanceOf(HTMLInputElement)
  );
  return harness;
}

it('types the key pressed right after c into the search box in search mode', async () => {
  const { createEmail } = await openWithC();
  type('e');
  type('m');
  expect(createEmail).not.toHaveBeenCalled();
  expect(createMenuOpen()).toBe(true);
  const input = document.activeElement;
  expect(input instanceof HTMLInputElement && input.value).toBe('em');
});

it('types shift and a letter after c into the search box in search mode', async () => {
  const { createEmail } = await openWithC();
  type('E', true);
  expect(createEmail).not.toHaveBeenCalled();
  expect(createMenuOpen()).toBe(true);
  const input = document.activeElement;
  expect(input instanceof HTMLInputElement && input.value).toBe('E');
});

it('keeps keys typed before the launcher mounts without running shortcuts', async () => {
  const { createEmail, dialog, goTo, markDone, page, setLayoutLoaded } =
    renderHarness();
  setLayoutLoaded(false);
  const reopen = () => {
    setCreateMenuOpen(false);
    page.focus();
  };
  const expectNothingRan = () => {
    expect(createEmail).not.toHaveBeenCalled();
    expect(markDone).not.toHaveBeenCalled();
    expect(goTo).not.toHaveBeenCalled();
    expect(createMenuOpen()).toBe(true);
  };

  // Right after c, while the c shortcut's scope is active.
  reopen();
  press('c');
  press('e');
  press('g');
  expectNothingRan();

  // Rolling from c into the letter releases c while the letter is held.
  reopen();
  keyDown('c');
  keyDown('e');
  keyUp('c');
  keyUp('e');
  press('e');
  press('g');
  expectNothingRan();

  // After the dialog has focused itself.
  reopen();
  press('c');
  dialog().focus();
  press('e');
  press('g');
  expectNothingRan();

  press('Backspace');
  press('G', true);

  // Only this opening's text survives, and typing continues after mount.
  setLayoutLoaded(true);
  await vi.waitFor(() =>
    expect(document.activeElement).toBeInstanceOf(HTMLInputElement)
  );
  type('e');
  const input = document.activeElement;
  expect(input instanceof HTMLInputElement && input.value).toBe('eGe');
  expect(createEmail).not.toHaveBeenCalled();
});

it('runs the create shortcut after c with search mode off', async () => {
  const { createEmail, markDone, page, setLayoutLoaded } = await openWithC();
  press('/');
  await vi.waitFor(() =>
    expect(document.activeElement).not.toBeInstanceOf(HTMLInputElement)
  );
  press('e');
  expect(createEmail).toHaveBeenCalledOnce();
  expect(createMenuOpen()).toBe(false);

  // Before the launcher has mounted too.
  setLayoutLoaded(false);
  page.focus();
  press('c');
  press('e');
  expect(createEmail).toHaveBeenCalledTimes(2);
  expect(markDone).not.toHaveBeenCalled();
  expect(createMenuOpen()).toBe(false);

  // Search mode is a persisted preference: turn it back on.
  setLayoutLoaded(true);
  page.focus();
  press('c');
  await vi.waitFor(() => expect(document.activeElement).not.toBe(page));
  press('/');
  await vi.waitFor(() =>
    expect(document.activeElement).toBeInstanceOf(HTMLInputElement)
  );
});
