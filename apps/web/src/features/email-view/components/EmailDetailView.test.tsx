import type { EmailThreadHost } from '@app/features/email-thread/context/email-thread-context';
import { SplitLayoutContext } from '@components/app/split-layout/context';
import type { SplitContent } from '@components/app/split-layout/layoutManager';
import {
  attachGlobalDOMScope,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import { setActiveScope } from '@core/hotkey/state';
import { cleanup, render } from '@solidjs/testing-library';
import { createSignal, type JSX, onMount, type Signal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { EmailDetailView } from './EmailDetailView';

type KeyboardHandlers = Parameters<
  NonNullable<EmailThreadHost['registerKeyboard']>
>[0];
type DetailProps = {
  host: EmailThreadHost;
  listNavigation?: object;
  onBack: () => void;
  onClose: () => void;
  onTrashed: () => void;
  onEmailReminderSaved: () => Promise<void>;
  frame: (thread: () => JSX.Element) => JSX.Element;
};
type PhoneList = {
  onMarkedUnread?: () => void;
  onDeleted?: () => void;
  listNavigation?: object;
};

const state = vi.hoisted(() => ({
  splitScope: '',
  closeThread: vi.fn(),
  previous: null as SplitContent | null,
  openedFromList: undefined as unknown as Signal<{ id: string } | undefined>,
  selected: undefined as { id: string } | undefined,
  entryState: undefined as Record<string, unknown> | undefined,
  captors: {} as Record<string, () => unknown>,
  goBack: vi.fn(),
  canGoBack: true,
  close: vi.fn(),
  loadFailed: false,
  cancel: vi.fn(() => false),
  returnToRow: vi.fn(),
  afterReminderSaved: vi.fn(),
  detail: undefined as DetailProps | undefined,
  onTrashUndone: undefined as
    | ((emails: { id: string }[], undone: Promise<void>) => void)
    | undefined,
  stepKeysEnabled: undefined as (() => boolean) | undefined,
  touch: false,
  native: false,
  splits: [] as { id: string; content: SplitContent }[],
  phoneList: undefined as PhoneList | undefined,
}));

vi.mock('../email-view-context', () => ({
  useEmailView: () => ({
    closeThread: state.closeThread,
    selectedThread: () => state.selected,
    threadFocusRequest: () => undefined,
    requestThreadFocus: () => {},
    openedFromList: () => state.openedFromList[0](),
  }),
}));
vi.mock('../reader-pane', () => ({ useEmailReaderPane: () => undefined }));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanelOrThrow: () => ({
    splitHotkeyScope: state.splitScope,
    isPanelActive: () => true,
    handle: {
      id: 'thread-split',
      previousContent: () => state.previous,
      canGoBack: () => state.canGoBack,
      goBack: state.goBack,
      close: state.close,
      currentEntryState: () => state.entryState,
      captureEntryState: () => {},
      registerEntryStateCaptor: (key: string, read: () => unknown) => {
        state.captors[key] = read;
        return () => {};
      },
    },
  }),
  useCanAutofocusSplitContent: () => false,
  useSplitDisplayName: () => {},
}));
vi.mock('@components/app/split-layout/utils/createSplitAutofocus', () => ({
  createSplitAutofocus: () => {},
}));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalNotificationSource: () => ({}),
}));
vi.mock('@components/app/side-panel', () => ({
  SidePanel: { Root: (props: { children: JSX.Element }) => props.children },
}));
vi.mock('@queries/email/thread', () => ({
  useThreadQuery: () => ({
    get isError() {
      return state.loadFailed;
    },
    get isSuccess() {
      return !state.loadFailed;
    },
    isLoading: false,
    error: new Error('Network error occurred'),
    refetch: () => Promise.resolve(),
  }),
}));
vi.mock('@app/features/email-thread/queries/thread-source', () => ({
  createEmailThreadSource: () => ({
    thread: () => (state.loadFailed ? undefined : { messages: [] }),
    isLocalDraft: () => false,
  }),
}));
vi.mock('@app/observability/flow', () => ({ usePending: () => {} }));
vi.mock('@app/features/next-soup/actions', () => ({
  useBlockEntityCommands: (options: {
    onTrashUndone: typeof state.onTrashUndone;
  }) => {
    state.onTrashUndone = options.onTrashUndone;
  },
}));
vi.mock('../use-email-detail-list-navigation', () => ({
  useEmailDetailListNavigation: () => ({
    returnToRow: state.returnToRow,
    afterReminderSaved: state.afterReminderSaved,
  }),
}));
vi.mock('@app/components/entity-detail/use-list-navigation-hotkeys', () => ({
  useListNavigationHotkeys: (options: { enabled: () => boolean }) => {
    state.stepKeysEnabled = options.enabled;
  },
}));
vi.mock('@block-email/util/emailHotkeys', () => ({
  registerEmailHotkeys: () => {},
}));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => state.touch,
}));
vi.mock('@core/mobile/isNativeMobilePlatform', () => ({
  isNativeMobilePlatform: () => state.native,
}));
vi.mock(
  import('@core/mobile/native-network-status'),
  async (importOriginal) => ({
    ...(await importOriginal()),
    nativeNetworkStatus: () => 'online',
  })
);
vi.mock('@notifications', () => ({ EmailReadMarker: () => null }));
vi.mock('../views/mobile/email-detail', () => ({
  MobileEmailDetail: (props: { list: PhoneList }) => {
    state.phoneList = props.list;
    return null;
  },
}));
// The thread content registers its keys once it renders, as
// thread-navigation does.
vi.mock('../views/email-detail', () => ({
  EmailDetail: (props: DetailProps) => {
    state.detail = props;
    return props.frame(() => {
      onMount(() =>
        props.host.registerKeyboard?.({
          cancel: state.cancel,
        } as unknown as KeyboardHandlers)
      );
      return <p>Thread content</p>;
    });
  },
}));

beforeEach(() => {
  state.closeThread.mockReset();
  state.previous = null;
  state.openedFromList = createSignal<{ id: string } | undefined>();
  state.selected = { id: 'thread-1' };
  state.entryState = undefined;
  state.captors = {};
  state.goBack.mockReset();
  state.canGoBack = true;
  state.close.mockReset();
  state.cancel.mockReset().mockReturnValue(false);
  state.returnToRow.mockReset();
  state.afterReminderSaved.mockReset();
  state.detail = undefined;
  state.onTrashUndone = undefined;
  state.stepKeysEnabled = undefined;
  state.touch = false;
  state.native = false;
  state.splits = [];
  state.phoneList = undefined;
});
afterEach(() => {
  cleanup();
  setActiveScope('global');
});

function press(key: string) {
  document.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }));
  document.dispatchEvent(new KeyboardEvent('keyup', { key, bubbles: true }));
}

function renderThread(loadFailed: boolean) {
  state.loadFailed = loadFailed;
  function Harness() {
    useHotKeyRoot();
    const [attachSplit, splitScope] = useHotkeyDOMScope('email-split');
    state.splitScope = splitScope;
    return (
      <div ref={(element) => attachGlobalDOMScope(element)}>
        <div ref={attachSplit} tabIndex={0} data-testid="split">
          <SplitLayoutContext.Provider
            value={{ manager: { splits: () => state.splits } } as never}
          >
            <EmailDetailView thread={{ id: 'thread-1' }} />
          </SplitLayoutContext.Provider>
        </div>
      </div>
    );
  }
  const view = render(() => <Harness />);
  view.getByTestId('split').focus();
  return view;
}

it('goes back to the list on Escape when the thread failed to load', () => {
  const view = renderThread(true);
  expect(view.getByText('Unable to load this email')).toBeTruthy();

  press('Escape');

  expect(state.closeThread).toHaveBeenCalledOnce();
});

it('unwinds thread state on Escape before going back to the list', () => {
  const view = renderThread(false);
  expect(view.getByText('Thread content')).toBeTruthy();

  state.cancel.mockReturnValueOnce(true);
  press('Escape');
  expect(state.cancel).toHaveBeenCalledOnce();
  expect(state.closeThread).not.toHaveBeenCalled();

  press('Escape');
  expect(state.closeThread).toHaveBeenCalledOnce();
});

it('goes back to Search on Escape when the thread was opened from it', () => {
  state.previous = { type: 'component', id: 'search' };
  const view = renderThread(false);
  expect(view.getByText('Thread content')).toBeTruthy();

  press('Escape');

  expect(state.goBack).toHaveBeenCalledOnce();
  expect(state.closeThread).not.toHaveBeenCalled();
});

it('leaves a thread opened from Search back to Search every way out', () => {
  state.previous = { type: 'component', id: 'search' };
  renderThread(false);
  const detail = state.detail!;
  detail.onBack();
  detail.onTrashed();
  detail.onClose();
  detail.host.returnToList?.();
  expect(state.goBack).toHaveBeenCalledTimes(4);
  expect(state.closeThread).not.toHaveBeenCalled();
});

it('opens the Mail list from the Back of a thread Mail brought back on entry', () => {
  state.previous = { type: 'component', id: 'notifications' };
  state.entryState = { 'email.listOpenedThread': 'thread-1' };
  renderThread(false);
  const detail = state.detail!;
  expect(detail.listNavigation).toBeDefined();
  expect(state.stepKeysEnabled?.()).toBe(true);

  detail.onBack();
  press('Escape');

  expect(state.closeThread).toHaveBeenCalledTimes(2);
  expect(state.goBack).not.toHaveBeenCalled();
});

it("keeps a thread opened from Search out of Mail's list", async () => {
  state.previous = { type: 'component', id: 'search' };
  renderThread(false);
  const detail = state.detail!;
  expect(detail.listNavigation).toBeUndefined();
  expect(detail.host.listNavigation).toBeUndefined();
  expect(state.stepKeysEnabled?.()).toBe(false);
  await detail.onEmailReminderSaved();
  expect(state.afterReminderSaved).not.toHaveBeenCalled();
  state.onTrashUndone?.([{ id: 'thread-1' }], Promise.resolve());
  expect(state.returnToRow).not.toHaveBeenCalled();
});

it("walks Mail's list from a thread reached from Mail", async () => {
  state.previous = { type: 'component', id: 'mail' };
  renderThread(false);
  const detail = state.detail!;
  expect(detail.listNavigation).toBeDefined();
  expect(detail.host.listNavigation).toBe(detail.listNavigation);
  expect(state.stepKeysEnabled?.()).toBe(true);
  detail.onTrashed();
  expect(state.closeThread).toHaveBeenCalledOnce();
  await detail.onEmailReminderSaved();
  expect(state.afterReminderSaved).toHaveBeenCalledOnce();
  state.onTrashUndone?.([{ id: 'thread-1' }], Promise.resolve());
  expect(state.returnToRow).toHaveBeenCalledOnce();
});

it("keeps a thread Mail's list opened in its list after the pane's cursor replaced Mail's entry", () => {
  state.previous = { type: 'component', id: 'home' };
  state.openedFromList[1]({ id: 'thread-1' });
  renderThread(false);
  const detail = state.detail!;
  expect(detail.listNavigation).toBeDefined();
  expect(detail.host.listNavigation).toBe(detail.listNavigation);
  expect(state.captors['email.listOpenedThread']?.()).toBe('thread-1');
  detail.onTrashed();
  detail.onClose();
  expect(state.closeThread).toHaveBeenCalledTimes(2);
  expect(state.goBack).not.toHaveBeenCalled();
});

it("keeps a thread Mail's list opened in its list when the list opens another beside it", () => {
  state.previous = { type: 'component', id: 'home' };
  state.openedFromList[1]({ id: 'thread-1' });
  renderThread(false);
  state.openedFromList[1]({ id: 'thread-2' });
  const detail = state.detail!;
  expect(detail.listNavigation).toBeDefined();
  expect(state.stepKeysEnabled?.()).toBe(true);
  detail.onTrashed();
  expect(state.closeThread).toHaveBeenCalledOnce();
  expect(state.goBack).not.toHaveBeenCalled();
});

it("keeps a thread Mail's list opened in its list when Back brings it back", () => {
  state.previous = { type: 'component', id: 'home' };
  state.entryState = { 'email.listOpenedThread': 'thread-1' };
  renderThread(false);
  const detail = state.detail!;
  expect(detail.listNavigation).toBeDefined();
  detail.onTrashed();
  expect(state.closeThread).toHaveBeenCalledOnce();
  expect(state.goBack).not.toHaveBeenCalled();
});

it('opens the Mail list when the Search before a thread is open in another split', () => {
  state.previous = { type: 'component', id: 'search' };
  state.canGoBack = false;
  renderThread(false);
  state.detail!.onTrashed();
  expect(state.closeThread).toHaveBeenCalledOnce();
  expect(state.close).not.toHaveBeenCalled();
});

it('leaves a thread opened from Search back to Search on a phone', () => {
  state.touch = true;
  state.previous = { type: 'component', id: 'search' };
  renderThread(false);
  const list = state.phoneList!;
  expect(list.listNavigation).toBeUndefined();
  list.onDeleted?.();
  list.onMarkedUnread?.();
  expect(state.goBack).toHaveBeenCalledTimes(2);
  expect(state.closeThread).not.toHaveBeenCalled();
});

it('closes the pane of a thread opened from Search in the native app', () => {
  state.touch = true;
  state.native = true;
  state.canGoBack = false;
  state.splits = [
    { id: 'search-split', content: { type: 'component', id: 'search' } },
    { id: 'thread-split', content: { type: 'component', id: 'mail' } },
  ];
  renderThread(false);
  const list = state.phoneList!;
  expect(list.listNavigation).toBeUndefined();
  list.onDeleted?.();
  expect(state.close).toHaveBeenCalledOnce();
  expect(state.goBack).not.toHaveBeenCalled();
  expect(state.closeThread).not.toHaveBeenCalled();
});

it("keeps a thread opened from Mail in Mail's list in the native app", () => {
  state.touch = true;
  state.native = true;
  state.splits = [
    { id: 'mail-split', content: { type: 'component', id: 'mail' } },
    { id: 'thread-split', content: { type: 'component', id: 'mail' } },
  ];
  renderThread(false);
  const list = state.phoneList!;
  expect(list.listNavigation).toBeDefined();
  list.onDeleted?.();
  expect(state.closeThread).toHaveBeenCalledOnce();
});
