import type { EmailEntity } from '@entity';
import { createRoot, createSignal } from 'solid-js';
import {
  afterEach,
  beforeEach,
  describe,
  expect,
  it,
  onTestFinished,
  vi,
} from 'vitest';
import { EmailReaderPaneContext } from './reader-pane';
import { useEmailDetailListNavigation } from './use-email-detail-list-navigation';

const mocks = vi.hoisted(() => ({
  view: vi.fn(),
  open: vi.fn(),
  failure: vi.fn(),
  loadMore: vi.fn(),
  focus: vi.fn(),
  setAnchor: vi.fn(),
  readerScopeActive: vi.fn(),
  splitActive: vi.fn(),
  focusList: vi.fn(),
  touch: vi.fn(),
}));
vi.mock('./email-view-context', () => ({ useEmailView: mocks.view }));
vi.mock('@components/app/split-layout/layoutUtils', async (importOriginal) => ({
  ...(await importOriginal<
    typeof import('@components/app/split-layout/layoutUtils')
  >()),
  useSplitPanel: () => ({ isPanelActive: mocks.splitActive }),
}));
vi.mock('@core/hotkey/utils', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@core/hotkey/utils')>()),
  isScopeInActiveBranch: mocks.readerScopeActive,
}));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: mocks.touch,
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { failure: mocks.failure },
}));
vi.mock(
  '@app/components/list',
  async () => await import('@app/components/list/use-list-detail-navigation')
);
const disposals: (() => void)[] = [];
beforeEach(() => {
  vi.resetAllMocks();
  mocks.splitActive.mockReturnValue(true);
});
afterEach(() => {
  for (const dispose of disposals.splice(0)) dispose();
});
function setup(
  ids: string[],
  current = 'b',
  options: { inPane?: boolean } = {}
) {
  const [rows, setRows] = createSignal(ids);
  const [threadId, setThreadId] = createSignal(current);
  const [hasMore, setHasMore] = createSignal(false);
  const [cursor, setCursor] = createSignal<string>();
  const [selected, setSelected] = createSignal<{ id: string }>();
  mocks.focus.mockImplementation((key: string) => setCursor(key));
  mocks.open.mockReturnValue(true);
  mocks.view.mockReturnValue({
    source: {
      items: () =>
        rows().map((id) =>
          id === 'more'
            ? { kind: 'load-more' }
            : {
                kind: 'entity',
                id: `row:${id}`,
                entity: { type: 'email', id, name: id } as EmailEntity,
              }
        ),
      hasMore,
      loadMore: mocks.loadMore,
      error: () => undefined,
    },
    openThread: mocks.open,
    focusList: mocks.focusList,
    selectedThread: selected,
    threadShownElsewhere: () => true,
    list: {
      focus: { set: mocks.focus, key: cursor },
      selection: { setAnchor: mocks.setAnchor },
    },
  });
  let disposeNavigation!: () => void;
  const navigation = createRoot((dispose) => {
    disposeNavigation = dispose;
    disposals.push(dispose);
    if (!options.inPane) return useEmailDetailListNavigation(threadId);
    let inPane!: ReturnType<typeof useEmailDetailListNavigation>;
    EmailReaderPaneContext.Provider({
      value: { hotkeyScope: 'email-reader', focusList: () => {} },
      get children() {
        inPane = useEmailDetailListNavigation(threadId);
        return null;
      },
    });
    return inPane;
  });
  return {
    navigation,
    setRows,
    setHasMore,
    setThreadId,
    setCursor,
    setSelected,
    disposeNavigation,
  };
}
describe('thread navigation after the open thread leaves the list', () => {
  it('keeps next and previous on its former neighbours', async () => {
    const { navigation, setRows } = setup(['a', 'b', 'c']);
    // Replying in Signal marks the thread done, which removes its row.
    setRows(['a', 'c']);
    expect(navigation.canNext()).toBe(true);
    expect(navigation.canPrevious()).toBe(true);
    await navigation.navigate(1);
    expect(mocks.open).toHaveBeenLastCalledWith(
      { id: 'c', fallbackName: 'c' },
      { keepActive: true }
    );
    await navigation.navigate(-1);
    expect(mocks.open).toHaveBeenLastCalledWith(
      { id: 'a', fallbackName: 'a' },
      { keepActive: true }
    );
  });
  it('steps into a load-more row that followed the removed thread', async () => {
    const { navigation, setRows } = setup(['a', 'b', 'more', 'c']);
    setRows(['a', 'more', 'c']);
    mocks.loadMore.mockImplementation(async () => setRows(['a', 'x', 'c']));
    await navigation.navigate(1);
    expect(mocks.loadMore).toHaveBeenCalledOnce();
    expect(mocks.open).toHaveBeenLastCalledWith(
      { id: 'x', fallbackName: 'x' },
      { keepActive: true }
    );
  });
  it('steps from where the thread was opened after it moves', async () => {
    const { navigation, setRows } = setup(['a', 'b', 'c', 'd']);
    // A reply draft lifts the open thread to the top of Signal.
    setRows(['b', 'a', 'c', 'd']);
    await navigation.navigate(1);
    expect(mocks.open).toHaveBeenLastCalledWith(
      { id: 'c', fallbackName: 'c' },
      { keepActive: true }
    );
    await navigation.navigate(-1);
    expect(mocks.open).toHaveBeenLastCalledWith(
      { id: 'a', fallbackName: 'a' },
      { keepActive: true }
    );
  });
  it('has no previous when the removed thread was first', () => {
    const { navigation, setRows } = setup(['a', 'b', 'c'], 'a');
    setRows(['b', 'c']);
    expect(navigation.canPrevious()).toBe(false);
    expect(navigation.canNext()).toBe(true);
  });
});
describe('email reminder navigation', () => {
  it('advances after the server event removes the saved row', async () => {
    const { navigation, setRows } = setup(['a', 'b', 'c']);
    setRows(['a', 'c']);
    await navigation.afterReminderSaved?.();
    expect(mocks.open).toHaveBeenCalledWith(
      { id: 'c', fallbackName: 'c' },
      { keepActive: true }
    );
  });
  it('skips neighbors that no longer belong to the live filtered list', async () => {
    const { navigation, setRows } = setup(['a', 'b', 'c', 'd']);
    setRows(['a', 'd']);
    await navigation.afterReminderSaved?.();
    expect(mocks.open).toHaveBeenCalledWith(
      { id: 'd', fallbackName: 'd' },
      { keepActive: true }
    );
  });
  it('falls back to a surviving previous email', async () => {
    const { navigation, setRows } = setup(['a', 'b', 'c']);
    setRows(['a']);
    await navigation.afterReminderSaved?.();
    expect(mocks.open).toHaveBeenCalledWith(
      { id: 'a', fallbackName: 'a' },
      { keepActive: true }
    );
  });
  it('loads the next page before falling back when the removed email was last', async () => {
    const { navigation, setRows, setHasMore } = setup(['a', 'b']);
    setHasMore(true);
    setRows(['a']);
    mocks.loadMore.mockImplementation(async () => {
      setRows(['a', 'c']);
      setHasMore(false);
    });
    await navigation.afterReminderSaved?.();
    expect(mocks.loadMore).toHaveBeenCalledOnce();
    expect(mocks.open).toHaveBeenCalledWith(
      { id: 'c', fallbackName: 'c' },
      { keepActive: true }
    );
  });
  it('does not navigate after the detail changes during pagination', async () => {
    const { navigation, setRows, setHasMore, setThreadId } = setup(['a', 'b']);
    setHasMore(true);
    setRows(['a']);
    mocks.loadMore.mockImplementation(async () => {
      setRows(['a', 'c']);
      setThreadId('other');
      setHasMore(false);
    });
    await navigation.afterReminderSaved?.();
    expect(mocks.open).not.toHaveBeenCalled();
  });
  it('does not reopen a removed candidate when the list becomes empty', async () => {
    const { navigation, setRows } = setup(['a', 'b', 'c']);
    setRows([]);
    await navigation.afterReminderSaved?.();
    expect(mocks.open).not.toHaveBeenCalled();
  });
  it('keeps the normal navigation path when the saved row remains in the source', async () => {
    const { navigation } = setup(['a', 'b', 'c']);
    await navigation.afterReminderSaved?.();
    expect(mocks.open).toHaveBeenCalledWith(
      { id: 'c', fallbackName: 'c' },
      { keepActive: true }
    );
  });
});

describe('Undo of a done from a thread that replaced the list', () => {
  it('reopens the thread with the keyboard and puts the cursor back on its row', async () => {
    const { navigation, setRows, setThreadId, disposeNavigation } = setup([
      'a',
      'b',
      'c',
    ]);
    let navigateBack: (() => void) | undefined;
    await navigation.markDone?.((options) => {
      navigateBack = options?.navigateBack;
      setRows(['a', 'c']);
      return true;
    });
    setThreadId('c');
    disposeNavigation();
    mocks.focus.mockClear();

    navigateBack?.();

    expect(mocks.open).toHaveBeenLastCalledWith(
      { id: 'b', fallbackName: 'b' },
      { replace: false, takeKeyboard: true, keepActive: false }
    );
    setRows(['a', 'b', 'c']);
    await vi.waitFor(() =>
      expect(mocks.focus).toHaveBeenLastCalledWith('row:b', {
        reason: 'programmatic',
        force: true,
      })
    );
    expect(mocks.setAnchor).toHaveBeenLastCalledWith('row:b');
  });

  it('leaves the keyboard in the split an Undo was made from', async () => {
    const { navigation, setRows, setThreadId, disposeNavigation } = setup([
      'a',
      'b',
      'c',
    ]);
    let navigateBack: (() => void) | undefined;
    await navigation.markDone?.((options) => {
      navigateBack = options?.navigateBack;
      setRows(['a', 'c']);
      return true;
    });
    setThreadId('c');
    disposeNavigation();
    mocks.splitActive.mockReturnValue(false);

    navigateBack?.();

    expect(mocks.open).toHaveBeenLastCalledWith(
      { id: 'b', fallbackName: 'b' },
      { replace: false, takeKeyboard: false, keepActive: true }
    );
  });
});

describe('Undo of a Trash that closed the thread', () => {
  it('gives the list the keyboard at once and puts the cursor back on its row once listed', async () => {
    const { navigation, setRows, disposeNavigation } = setup(['a', 'b', 'c']);
    setRows(['a', 'c']);
    disposeNavigation();
    mocks.focus.mockClear();

    navigation.returnToRow('b');

    expect(mocks.focusList).toHaveBeenCalledOnce();
    expect(mocks.open).not.toHaveBeenCalled();
    setRows(['a', 'b', 'c']);
    await vi.waitFor(() =>
      expect(mocks.focus).toHaveBeenLastCalledWith('row:b', {
        reason: 'programmatic',
        force: true,
      })
    );
    expect(mocks.setAnchor).toHaveBeenLastCalledWith('row:b');
  });

  it('leaves the keyboard in the split an Undo was made from', () => {
    const { navigation } = setup(['a', 'b', 'c']);
    mocks.splitActive.mockReturnValue(false);

    navigation.returnToRow('b');

    expect(mocks.focusList).not.toHaveBeenCalled();
    expect(mocks.focus).toHaveBeenLastCalledWith('row:b', {
      reason: 'programmatic',
      force: true,
    });
  });

  it('leaves a cursor moved before the restored thread is listed again', async () => {
    const { navigation, setRows, setCursor } = setup(['a', 'b', 'c'], 'b', {
      inPane: true,
    });
    setRows(['a', 'c']);
    navigation.returnToRow('b');
    setCursor('row:a');
    mocks.focus.mockClear();
    setRows(['a', 'b', 'c']);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(mocks.focus).not.toHaveBeenCalled();
  });

  it('puts the cursor back when only the restore brings the row back, however long it takes', async () => {
    vi.useFakeTimers();
    onTestFinished(() => {
      vi.useRealTimers();
    });
    const { navigation, setRows } = setup(['a', 'b', 'c']);
    setRows(['a', 'c']);
    let answer!: () => void;
    const undone = new Promise<void>((resolve) => {
      answer = resolve;
    });

    navigation.returnToRow('b', undone);
    await vi.advanceTimersByTimeAsync(5_000);
    answer();
    setRows(['a', 'b', 'c']);
    await vi.advanceTimersByTimeAsync(10);

    expect(mocks.focus).toHaveBeenLastCalledWith('row:b', {
      reason: 'programmatic',
      force: true,
    });
  });

  it('leaves the cursor and the keyboard to a thread opened since the Trash', () => {
    const { navigation, setSelected } = setup(['a', 'b', 'c']);
    setSelected({ id: 'a' });

    navigation.returnToRow('b');

    expect(mocks.focusList).not.toHaveBeenCalled();
    expect(mocks.focus).not.toHaveBeenCalled();
  });

  it('leaves the cursor to a thread opened while the row was coming back', async () => {
    const { navigation, setRows, setSelected } = setup(['a', 'b', 'c']);
    setRows(['a', 'c']);
    navigation.returnToRow('b');
    setSelected({ id: 'x' });
    mocks.focus.mockClear();
    setRows(['a', 'b', 'c']);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(mocks.focus).not.toHaveBeenCalled();
  });

  it('changes nothing on a touch screen', () => {
    const { navigation } = setup(['a', 'b', 'c']);
    mocks.touch.mockReturnValue(true);

    navigation.returnToRow('b');

    expect(mocks.focusList).not.toHaveBeenCalled();
    expect(mocks.focus).not.toHaveBeenCalled();
  });
});

describe('thread navigation in the reading pane', () => {
  it('moves the list cursor and replaces history with each step', async () => {
    const { navigation } = setup(['a', 'b', 'c'], 'b', { inPane: true });
    navigation.next();
    await vi.waitFor(() =>
      expect(mocks.open).toHaveBeenLastCalledWith(
        { id: 'c', fallbackName: 'c' },
        { replace: true, keepActive: true, takeKeyboard: true }
      )
    );
    expect(mocks.focus).toHaveBeenLastCalledWith('row:c', {
      reason: 'programmatic',
    });
  });

  it('steps with keepActive, so its split keeps its keys if another split shows the thread', async () => {
    const { navigation } = setup(['a', 'b', 'c'], 'b', { inPane: true });
    navigation.previous();
    await vi.waitFor(() =>
      expect(mocks.open).toHaveBeenLastCalledWith(
        { id: 'a', fallbackName: 'a' },
        expect.objectContaining({ keepActive: true })
      )
    );
  });

  it('returns the pane and the cursor to the thread an Undo of its done restores', async () => {
    const { navigation, setRows, setThreadId, disposeNavigation } = setup(
      ['a', 'b', 'c'],
      'b',
      { inPane: true }
    );
    let navigateBack: (() => void) | undefined;
    await navigation.markDone?.((options) => {
      navigateBack = options?.navigateBack;
      setRows(['a', 'c']);
      return true;
    });
    expect(mocks.focus).toHaveBeenLastCalledWith('row:c', {
      reason: 'programmatic',
    });
    // The pane's thread view moves on to the next thread.
    setThreadId('c');
    disposeNavigation();
    mocks.focus.mockClear();

    navigateBack?.();

    expect(mocks.open).toHaveBeenLastCalledWith(
      { id: 'b', fallbackName: 'b' },
      { replace: true, takeKeyboard: true, keepActive: false }
    );
    expect(mocks.focus).not.toHaveBeenCalled();
    setRows(['a', 'b', 'c']);
    await vi.waitFor(() =>
      expect(mocks.focus).toHaveBeenLastCalledWith('row:b', {
        reason: 'programmatic',
        force: true,
      })
    );
    expect(mocks.setAnchor).toHaveBeenLastCalledWith('row:b');
  });

  it('leaves the list alone when the Email view has gone before the Undo', async () => {
    const { navigation, setRows } = setup(['a', 'b', 'c'], 'b', {
      inPane: true,
    });
    let navigateBack: (() => void) | undefined;
    await navigation.markDone?.((options) => {
      navigateBack = options?.navigateBack;
      setRows(['a', 'c']);
      return true;
    });
    mocks.focus.mockClear();
    mocks.open.mockReturnValue(false);

    navigateBack?.();
    setRows(['a', 'b', 'c']);
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(mocks.focus).not.toHaveBeenCalled();
  });

  it('leaves a cursor moved before the restored thread is listed again', async () => {
    const { navigation, setRows, setCursor } = setup(['a', 'b', 'c'], 'b', {
      inPane: true,
    });
    let navigateBack: (() => void) | undefined;
    await navigation.markDone?.((options) => {
      navigateBack = options?.navigateBack;
      setRows(['a', 'c']);
      return true;
    });
    navigateBack?.();
    setCursor('row:a');
    mocks.focus.mockClear();
    setRows(['a', 'b', 'c']);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(mocks.focus).not.toHaveBeenCalled();
  });

  it('hands the keyboard to the thread j opens', async () => {
    const { navigation } = setup(['a', 'b', 'c'], 'b', { inPane: true });
    navigation.next();
    await vi.waitFor(() =>
      expect(mocks.open).toHaveBeenCalledExactlyOnceWith(
        { id: 'c', fallbackName: 'c' },
        expect.objectContaining({ takeKeyboard: true })
      )
    );
  });

  it('hands the keyboard to the thread a done moves on to', async () => {
    const { navigation } = setup(['a', 'b', 'c'], 'b', { inPane: true });
    const archiveThread = vi.fn(() => true);

    await expect(navigation.markDone(archiveThread)).resolves.toBe(true);

    expect(mocks.open).toHaveBeenCalledExactlyOnceWith(
      { id: 'c', fallbackName: 'c' },
      { replace: true, keepActive: true, takeKeyboard: true }
    );
  });

  it('leaves the keyboard where it went while the step waited', async () => {
    const { navigation } = setup(['a', 'b', 'c'], 'b', { inPane: true });
    const elsewhere = document.body.appendChild(
      document.createElement('input')
    );
    disposals.push(() => elsewhere.remove());
    elsewhere.focus();
    mocks.readerScopeActive.mockReturnValue(false);

    navigation.next();

    await vi.waitFor(() =>
      expect(mocks.open).toHaveBeenCalledExactlyOnceWith(
        { id: 'c', fallbackName: 'c' },
        expect.objectContaining({ takeKeyboard: false })
      )
    );
  });

  it('leaves the keyboard to the split that was clicked while the step waited', async () => {
    const { navigation } = setup(['a', 'b', 'c'], 'b', { inPane: true });
    mocks.splitActive.mockReturnValue(false);

    navigation.next();

    await vi.waitFor(() =>
      expect(mocks.open).toHaveBeenCalledExactlyOnceWith(
        { id: 'c', fallbackName: 'c' },
        expect.objectContaining({ takeKeyboard: false })
      )
    );
  });

  it('hands the keyboard on while the reader still has it', async () => {
    const { navigation } = setup(['a', 'b', 'c'], 'b', { inPane: true });
    const button = document.body.appendChild(document.createElement('button'));
    disposals.push(() => button.remove());
    button.focus();
    mocks.readerScopeActive.mockImplementation(
      (scope: string) => scope === 'email-reader'
    );

    navigation.next();

    await vi.waitFor(() =>
      expect(mocks.open).toHaveBeenCalledExactlyOnceWith(
        { id: 'c', fallbackName: 'c' },
        expect.objectContaining({ takeKeyboard: true })
      )
    );
  });
});
