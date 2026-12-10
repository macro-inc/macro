import { CREATE_MENU_COMMAND_SCOPE } from '@app/constants/hotkeys';
import { MobileSettingsProvider } from '@app/features/settings/context/mobile-settings';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { setHotkeyRoot } from '@app/signal/hotkeyRoot';
import GlobalHotkeys from '@components/app/GlobalHotkeys';
import { UserContextProvider } from '@core/context/user';
import { getActiveCommandsFromScope } from '@core/hotkey/getCommands';
import {
  attachGlobalDOMScope,
  registerHotkey,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import {
  activeScope,
  clearPressedKeys,
  hotkeyTokenMap,
  setActiveScope,
} from '@core/hotkey/state';
import { type HotkeyToken, TOKENS } from '@core/hotkey/tokens';
import { runCommand } from '@core/hotkey/utils';
import { MutationUndoProvider } from '@queries/undo';
import { MemoryRouter, Route } from '@solidjs/router';
import { cleanup, render } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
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
import { createMenuOpen, LauncherShell, setCreateMenuOpen } from './Launcher';
import type { CreatableBlock } from './types';

afterEach(() => {
  cleanup();
  setCreateMenuOpen(false, false);
  clearPressedKeys();
  setActiveScope('global');
  vi.restoreAllMocks();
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
  const input = document.activeElement;
  const typed = keyDown(key, shiftKey);
  if (typed && input instanceof HTMLInputElement) {
    input.value += key;
    input.dispatchEvent(new InputEvent('input', { bubbles: true }));
  }
  keyUp(key, shiftKey);
}

function spyOnNestedCreate(token: HotkeyToken) {
  const command = hotkeyTokenMap()
    .get(token)
    ?.find((command) => command.scopeId === CREATE_MENU_COMMAND_SCOPE);
  if (!command?.keyDownHandler) {
    throw new Error(`Create command not registered: ${token}`);
  }
  return vi.spyOn(command, 'keyDownHandler').mockImplementation(() => {
    setCreateMenuOpen(false, false);
    return true;
  });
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
    registerHotkey({
      hotkey: 'g',
      scopeId: 'global',
      description: 'Go to',
      keyDownHandler: () => {
        goTo();
        return true;
      },
    });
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
        <GlobalHotkeys />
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
    <QueryClientProvider client={new QueryClient()}>
      <UserContextProvider>
        <AnalyticsContextProvider>
          <MutationUndoProvider>
            <MobileSettingsProvider>
              <CreateContextProvider focusedPaneId={() => undefined}>
                <MemoryRouter>
                  <Route path="/" component={Harness} />
                </MemoryRouter>
              </CreateContextProvider>
            </MobileSettingsProvider>
          </MutationUndoProvider>
        </AnalyticsContextProvider>
      </UserContextProvider>
    </QueryClientProvider>
  ));
  return {
    createEmail,
    goTo,
    markDone,
    page: view.getByTestId('page'),
    dialog: () => view.getByTestId('dialog'),
    search: () => {
      const input = view.getByRole('textbox');
      if (!(input instanceof HTMLInputElement)) {
        throw new Error('Expected the launcher search textbox to be an input');
      }
      return input;
    },
    setLayoutLoaded,
  };
}

async function openWithC() {
  const harness = renderHarness();
  harness.page.focus();
  press('c');
  expect(createMenuOpen()).toBe(true);
  await Promise.resolve();
  expect(document.activeElement).toBe(harness.search());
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

it('keeps search keys before mount across page and dialog focus', async () => {
  const { dialog, goTo, markDone, page, search, setLayoutLoaded } =
    renderHarness();
  const nestedEmail = spyOnNestedCreate(TOKENS.create.email);
  setLayoutLoaded(false);

  page.focus();
  press('c');
  press('e');
  press('g');

  dialog().focus();
  press('e');
  press('g');
  expect(nestedEmail).not.toHaveBeenCalled();
  expect(markDone).not.toHaveBeenCalled();
  expect(goTo).not.toHaveBeenCalled();
  expect(createMenuOpen()).toBe(true);

  setLayoutLoaded(true);
  await Promise.resolve();
  expect(document.activeElement).toBe(search());
  type('e');
  expect(search().value).toBe('egege');
  expect(nestedEmail).not.toHaveBeenCalled();
});

it('keeps both letters typed during a rollover before the search input mounts', async () => {
  const { page, search, setLayoutLoaded } = renderHarness();
  const createDocument = spyOnNestedCreate(TOKENS.create.note);
  const createEmail = spyOnNestedCreate(TOKENS.create.email);
  setLayoutLoaded(false);
  page.focus();

  keyDown('c');
  expect(activeScope()).toBe(CREATE_MENU_COMMAND_SCOPE);
  keyDown('d');
  keyUp('c');
  keyUp('d');
  press('e');
  expect(createDocument).not.toHaveBeenCalled();
  expect(createEmail).not.toHaveBeenCalled();
  expect(createMenuOpen()).toBe(true);

  setLayoutLoaded(true);
  await Promise.resolve();
  expect(document.activeElement).toBe(search());
  expect(search().value).toBe('de');
});

it('discards buffered search text when the launcher closes before mount', async () => {
  const { page, search, setLayoutLoaded } = renderHarness();
  setLayoutLoaded(false);
  page.focus();

  press('c');
  expect(createMenuOpen()).toBe(true);
  press('d');
  press('Escape');
  expect(createMenuOpen()).toBe(false);

  press('c');
  expect(createMenuOpen()).toBe(true);
  press('e');
  setLayoutLoaded(true);
  await Promise.resolve();

  expect(document.activeElement).toBe(search());
  expect(search().value).toBe('e');
});

it('types into the mounted search input even when the create command scope is still active', async () => {
  const { search } = await openWithC();
  const createDocument = spyOnNestedCreate(TOKENS.create.note);
  setActiveScope(CREATE_MENU_COMMAND_SCOPE);

  type('d');

  expect(createDocument).not.toHaveBeenCalled();
  expect(search().value).toBe('d');
  expect(document.activeElement).toBe(search());
});

it('moves focus from the mounted launcher container to search and keeps the letter', async () => {
  const { search } = await openWithC();
  const createEmail = spyOnNestedCreate(TOKENS.create.email);
  const input = search();
  const container = input.closest<HTMLElement>('[data-hotkey-scope]');
  container?.focus();
  expect(document.activeElement).toBe(container);
  setActiveScope(CREATE_MENU_COMMAND_SCOPE);

  press('e');
  await Promise.resolve();

  expect(createEmail).not.toHaveBeenCalled();
  expect(input.value).toBe('e');
  expect(document.activeElement).toBe(input);
});

it('keeps typing in another dialog when the create command scope is still active', async () => {
  const { search } = await openWithC();
  const createEmail = spyOnNestedCreate(TOKENS.create.email);
  const launcherInput = search();
  const overlay = render(() => (
    <div role="dialog" aria-label="Other dialog">
      <input aria-label="Other search" />
    </div>
  ));
  const otherInput = overlay.getByRole('textbox', { name: 'Other search' });
  otherInput.focus();
  setActiveScope(CREATE_MENU_COMMAND_SCOPE);

  type('e');

  expect(createEmail).not.toHaveBeenCalled();
  expect(createMenuOpen()).toBe(true);
  expect(document.activeElement).toBe(otherInput);
  expect(otherInput).toHaveProperty('value', 'e');
  expect(launcherInput.value).toBe('');
});

it('runs the create shortcut after c with search mode off', async () => {
  const { createEmail, markDone, page, setLayoutLoaded } = await openWithC();
  const nestedEmail = spyOnNestedCreate(TOKENS.create.email);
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
  expect(nestedEmail).toHaveBeenCalledOnce();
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

it('can run a nested create action from the command palette while the launcher is closed', () => {
  renderHarness();
  const createDocument = spyOnNestedCreate(TOKENS.create.note);
  const command = getActiveCommandsFromScope(CREATE_MENU_COMMAND_SCOPE, {
    limitToCurrentScope: true,
  }).find((command) => command.hotkeyToken === TOKENS.create.note);
  if (!command) throw new Error('Document action is missing from the palette');

  expect(createMenuOpen()).toBe(false);
  runCommand(command);
  expect(createDocument).toHaveBeenCalledOnce();
});
