import { createListController } from '@app/components/list';
import type { EntityData } from '@entity';
import type { NotificationSource } from '@notifications';
import { createRoot, createSignal } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { SoupState } from '../create-soup-state';
import type { MarkDoneDelegate, PreparedMarkDone } from './mark-done-delegate';
import {
  type DoneWriteArgs,
  reportDoneWriteOutcomes,
} from './tests/done-write-fixture';

const mocks = vi.hoisted(() => ({
  splitHandle: {
    content: vi.fn(() => ({ id: 'other' })),
    referredFrom: vi.fn(() => undefined),
  },
  executeMarkEntitiesDone: vi.fn(
    async (_args: DoneWriteArgs) => [] as string[]
  ),
  executeMarkEntitiesUndone: vi.fn(async (_args: DoneWriteArgs) => {}),
  mutateAsync: vi.fn(async (_variables: unknown) => {}),
  openEntityInSplitFromUnifiedList: vi.fn(async () => {}),
  resolveMarkEntitiesDoneVariables: vi.fn(() => ({
    emailIds: [] as string[],
    notificationIds: [] as string[],
  })),
  toNotificationEntityRef: vi.fn(),
  mutationOptionsFactory: vi.fn(),
  delegatedOptionsFactory: vi.fn(),
  pushUndo: vi.fn(
    (_entry: {
      undo: () => Promise<void>;
      redo: () => Promise<void>;
      onUndone?: () => void;
      onRedone?: () => void;
    }) => ({ id: 'undo', undo: vi.fn(async () => {}), dispose: vi.fn() })
  ),
  applyOptimistic: vi.fn(() => ({
    applyUndone: vi.fn(),
    reapply: vi.fn(),
    rollback: vi.fn(),
    settle: vi.fn(),
    releaseGraphql: vi.fn(),
  })),
  delegatedMutateAsync: vi.fn(async (_variables: unknown) => {}),
  entityMutationNext: true,
}));

vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanel: () => ({ handle: mocks.splitHandle }),
}));

vi.mock(
  '@icon/system/regular/arrow-counter-clockwise.svg?component-solid',
  () => ({ default: () => null })
);

vi.mock('@core/component/Toast/Toast', () => ({
  toast: {
    dismiss: vi.fn(),
    failure: vi.fn(),
    success: vi.fn(),
    alert: vi.fn(),
  },
}));

// No normalized cache here: a no-op entity write rolls its hide back.
vi.mock('@queries/notification/state-cache', () => ({
  confirmEntityNotificationsDone: () => false,
}));
vi.mock('@queries/notification/entity-mutations', () => ({
  toNotificationEntityRef: mocks.toNotificationEntityRef,
  updateNotificationsForEntities: vi.fn(),
}));

vi.mock('./graphql-done-optimism', () => ({
  applyGraphqlDoneOptimistic: mocks.applyOptimistic,
}));

vi.mock('@queries/undo', () => ({
  useMutationUndoContext: () => ({ pushUndo: mocks.pushUndo }),
}));
vi.mock('@tanstack/solid-query', () => ({
  // makeMarkDoneAction builds the entity mutation, then the delegated one.
  useMutation: (optionsFactory: () => unknown) => {
    const entity = mocks.entityMutationNext;
    mocks.entityMutationNext = !entity;
    if (!entity) {
      mocks.delegatedOptionsFactory.mockImplementation(optionsFactory);
      return { mutateAsync: mocks.delegatedMutateAsync };
    }
    mocks.mutationOptionsFactory.mockImplementation(optionsFactory);
    return { mutateAsync: mocks.mutateAsync };
  },
}));

vi.mock('@app/features/next-soup/utils', () => ({
  executeMarkEntitiesDone: async (args: DoneWriteArgs) => {
    const [result] = await Promise.allSettled([
      mocks.executeMarkEntitiesDone(args),
    ]);
    reportDoneWriteOutcomes(args, result);
    if (result.status === 'rejected') throw result.reason;
    return result.value;
  },
  executeMarkEntitiesUndone: async (args: DoneWriteArgs) => {
    const [result] = await Promise.allSettled([
      mocks.executeMarkEntitiesUndone(args),
    ]);
    reportDoneWriteOutcomes(
      args,
      result.status === 'fulfilled'
        ? { status: 'fulfilled', value: [] }
        : result
    );
    if (result.status === 'rejected') throw result.reason;
  },
  openEntityInSplitFromUnifiedList: mocks.openEntityInSplitFromUnifiedList,
  resolveMarkEntitiesDoneVariables: mocks.resolveMarkEntitiesDoneVariables,
  restoreSoupFocus: vi.fn(),
}));

import { restoreSoupFocus } from '@app/features/next-soup/utils';
import { toEntityActionListState } from './entity-action-context';
import {
  canExecuteMarkDoneOnView,
  makeMarkDoneAction,
} from './make-mark-done-action';

const currentEntity = {
  type: 'email',
  id: 'current',
} as EntityData;
const nextEntity = {
  type: 'email',
  id: 'next',
} as EntityData;
const notificationSource = {} as NotificationSource;

function createSoup() {
  const focusSet = vi.fn();
  const nextRow = { id: 'next-row', original: nextEntity };
  const soup = {
    focus: {
      id: () => 'current-row',
      set: focusSet,
    },
    selection: {
      clear: vi.fn(),
    },
    items: {
      count: () => 2,
      get: vi.fn(),
    },
    navigate: {
      peekOffset: vi.fn(() => ({ index: 1, row: nextRow })),
    },
    collapseEntity: {
      shouldCollapse: () => false,
      callback: vi.fn(),
    },
  } as unknown as SoupState;
  return { soup, focusSet };
}

function createAction(delegate?: MarkDoneDelegate) {
  return createRoot((dispose) => ({
    action: makeMarkDoneAction({
      notificationSource: () => notificationSource,
      delegate: delegate ? () => delegate : undefined,
    }),
    dispose,
  }));
}

describe('canExecuteMarkDoneOnView', () => {
  it('allows mark done on every thread-listing mail tab', () => {
    for (const tab of [
      'important',
      'noise',
      'favorites',
      'calendar',
      'shared',
      'all',
    ]) {
      expect(canExecuteMarkDoneOnView('mail', tab)).toBe(true);
    }
  });

  it('keeps mark done off tabs whose rows are not triaged', () => {
    expect(canExecuteMarkDoneOnView('mail', 'drafts')).toBe(false);
    expect(canExecuteMarkDoneOnView('mail', 'sent')).toBe(false);
  });

  it('allows mark done on the archived tab', () => {
    expect(canExecuteMarkDoneOnView('mail', 'archived')).toBe(true);
  });

  it('allows mark done in Search but not in task lists', () => {
    expect(canExecuteMarkDoneOnView('search', 'all')).toBe(true);
    expect(canExecuteMarkDoneOnView('tasks', 'my-tasks')).toBe(false);
  });
});

describe('makeMarkDoneAction', () => {
  beforeEach(() => {
    mocks.splitHandle.content.mockReturnValue({ id: 'other' });
    mocks.splitHandle.referredFrom.mockReturnValue(undefined);
    mocks.executeMarkEntitiesDone.mockClear();
    mocks.executeMarkEntitiesDone.mockResolvedValue([]);
    mocks.executeMarkEntitiesUndone.mockClear();
    mocks.mutateAsync.mockReset();
    mocks.mutateAsync.mockResolvedValue(undefined);
    mocks.pushUndo.mockClear();
    mocks.applyOptimistic.mockClear();
    mocks.openEntityInSplitFromUnifiedList.mockClear();
    mocks.resolveMarkEntitiesDoneVariables.mockReset();
    mocks.resolveMarkEntitiesDoneVariables.mockReturnValue({
      emailIds: [],
      notificationIds: [],
    });
    mocks.toNotificationEntityRef.mockReset();
  });

  it('allows mark done on agent-session rows', () => {
    const { action, dispose } = createAction();

    expect(
      action.canExecute({
        type: 'agent_session',
        id: 'session-1',
      } as EntityData)
    ).toBe(true);
    expect(
      action.canExecute({ type: 'channel_message', id: 'msg-1' } as EntityData)
    ).toBe(false);
    dispose();
  });

  it('uses the agent-session entity target', async () => {
    mocks.resolveMarkEntitiesDoneVariables.mockReturnValue({
      emailIds: [],
      notificationIds: ['agent-notification'],
    });
    mocks.toNotificationEntityRef.mockReturnValue({
      type: 'agent_session',
      id: 'session-1',
    });
    const session = { type: 'agent_session', id: 'session-1' } as EntityData;
    const { action, dispose } = createAction();

    await action.execute([session]);

    expect(mocks.toNotificationEntityRef).toHaveBeenCalledWith(session);
    expect(mocks.mutateAsync).toHaveBeenCalledWith(
      expect.objectContaining({
        notificationIds: [],
        notificationEntities: [{ type: 'agent_session', id: 'session-1' }],
        notificationIdsByEntity: new Map([
          ['agent_session:session-1', ['agent-notification']],
        ]),
      })
    );
    dispose();
  });

  it('moves list focus without opening the next entity', async () => {
    const { soup } = createSoup();
    const { action, dispose } = createAction();

    await action.executeWithSoup([currentEntity], soup);

    expect(mocks.openEntityInSplitFromUnifiedList).not.toHaveBeenCalled();
    dispose();
  });

  it('uses an explicit navigation handler to open the next entity', async () => {
    const { soup } = createSoup();
    const onNavigate = vi.fn();
    const { action, dispose } = createAction();

    await action.executeWithSoup([currentEntity], soup, onNavigate);

    expect(onNavigate).toHaveBeenCalledWith({
      actionId: 'mark-done',
      entity: nextEntity,
    });
    expect(mocks.openEntityInSplitFromUnifiedList).not.toHaveBeenCalled();
    dispose();
  });

  it('passes no target to the navigation handler when no item remains', async () => {
    const { soup, focusSet } = createSoup();
    soup.navigate.peekOffset = vi.fn(() => undefined);
    const onNavigate = vi.fn();
    const { action, dispose } = createAction();

    await action.executeWithSoup([currentEntity], soup, onNavigate);

    expect(focusSet).toHaveBeenCalledWith(undefined);
    expect(onNavigate).toHaveBeenCalledWith({
      actionId: 'mark-done',
      entity: undefined,
    });
    dispose();
  });

  it('uses entity targets', async () => {
    mocks.resolveMarkEntitiesDoneVariables.mockReturnValue({
      emailIds: ['current'],
      notificationIds: ['notification-1'],
    });
    mocks.toNotificationEntityRef.mockReturnValue({
      type: 'email',
      id: 'current',
    });
    const { action, dispose } = createAction();

    await action.execute([currentEntity]);

    expect(mocks.mutateAsync).toHaveBeenCalledWith(
      expect.objectContaining({
        emailIds: ['current'],
        notificationIds: [],
        notificationEntities: [{ type: 'email', id: 'current' }],
        notificationIdsByEntity: new Map([
          ['email:current', ['notification-1']],
        ]),
      })
    );
    dispose();
  });

  it('keeps whole-channel inbox writes ID-based to exclude thread rows', async () => {
    mocks.splitHandle.content.mockReturnValue({ id: 'home' });
    mocks.resolveMarkEntitiesDoneVariables.mockReturnValue({
      emailIds: [],
      notificationIds: ['channel-notification'],
    });
    mocks.toNotificationEntityRef.mockReturnValue({
      type: 'channel',
      id: 'channel-1',
    });
    const channel = { type: 'channel', id: 'channel-1' } as EntityData;
    const { action, dispose } = createAction();

    await action.execute([channel]);

    expect(mocks.mutateAsync).toHaveBeenCalledWith(
      expect.objectContaining({
        notificationIds: ['channel-notification'],
        notificationEntities: [],
      })
    );
    dispose();
  });

  it('uses the canonical message entity for inbox channel-thread rows', async () => {
    mocks.splitHandle.content.mockReturnValue({ id: 'home' });
    mocks.resolveMarkEntitiesDoneVariables.mockReturnValue({
      emailIds: [],
      notificationIds: ['thread-notification'],
    });
    mocks.toNotificationEntityRef.mockReturnValue({
      type: 'channel_thread',
      id: 'root-message',
      messageId: 'root-message',
    });
    const thread = {
      type: 'channel_thread',
      id: 'root-message',
      messageId: 'root-message',
    } as EntityData;
    const { action, dispose } = createAction();

    await action.execute([thread]);

    expect(mocks.mutateAsync).toHaveBeenCalledWith(
      expect.objectContaining({
        notificationIds: [],
        notificationEntities: [
          {
            type: 'channel_thread',
            id: 'root-message',
            messageId: 'root-message',
          },
        ],
      })
    );
    dispose();
  });

  it('retains authoritative entity results for exact undo and ID-scoped redo', async () => {
    mocks.resolveMarkEntitiesDoneVariables.mockReturnValue({
      emailIds: ['current'],
      notificationIds: ['optimistic-notification'],
    });
    mocks.toNotificationEntityRef.mockReturnValue({
      type: 'email',
      id: 'current',
    });
    mocks.executeMarkEntitiesDone.mockResolvedValue([
      'authoritative-notification',
    ]);
    const { action, dispose } = createAction();
    await action.execute([currentEntity]);
    const variables = mocks.mutateAsync.mock.calls[0]?.[0] as {
      emailIds: string[];
      notificationIds: string[];
      notificationEntities: Array<{ type: string; id: string }>;
    };
    const mutationOptions = mocks.mutationOptionsFactory() as {
      onMutate: (input: typeof variables) => unknown;
      mutationFn: (input: typeof variables) => Promise<void>;
      onSuccess: (
        data: void,
        input: typeof variables,
        context: unknown
      ) => void;
    };

    const context = mutationOptions.onMutate(variables);
    await mutationOptions.mutationFn(variables);
    mutationOptions.onSuccess(undefined, variables, context);
    expect(mocks.executeMarkEntitiesDone).toHaveBeenCalledWith({
      emailIds: ['current'],
      notificationIds: [],
      notificationEntities: [{ type: 'email', id: 'current' }],
      onWriteSettled: expect.any(Function),
    });

    await mocks.pushUndo.mock.calls[0][0].undo();
    expect(mocks.executeMarkEntitiesUndone).toHaveBeenCalledWith({
      emailIds: ['current'],
      notificationIds: ['authoritative-notification'],
      onWriteSettled: expect.any(Function),
    });

    mocks.executeMarkEntitiesDone.mockClear();
    await mocks.pushUndo.mock.calls[0][0].redo();
    expect(mocks.executeMarkEntitiesDone).toHaveBeenCalledWith({
      emailIds: ['current'],
      notificationIds: ['authoritative-notification'],
      onWriteSettled: expect.any(Function),
    });
    dispose();
  });
});

describe('makeMarkDoneAction with a delegating list', () => {
  beforeEach(() => {
    mocks.mutateAsync.mockReset();
    mocks.delegatedMutateAsync.mockReset();
    mocks.resolveMarkEntitiesDoneVariables.mockClear();
  });

  function preparedDone() {
    const show = vi.fn();
    const undo = vi.fn(async () => {});
    const prepared: PreparedMarkDone = {
      hide: vi.fn(() => show),
      commit: vi.fn(async () => ({ undo })),
    };
    return { prepared, show, undo };
  }

  it('completes delegated rows through the delegate', async () => {
    const { prepared } = preparedDone();
    const delegate = {
      canComplete: () => true,
      prepare: vi.fn(() => prepared),
    };
    const { action, dispose } = createAction(delegate);

    await action.execute([currentEntity]);

    expect(delegate.prepare).toHaveBeenCalledWith([currentEntity]);
    expect(mocks.delegatedMutateAsync).toHaveBeenCalledWith(
      expect.objectContaining({ entities: [currentEntity], prepared })
    );
    expect(mocks.mutateAsync).not.toHaveBeenCalled();
    expect(mocks.resolveMarkEntitiesDoneVariables).not.toHaveBeenCalled();
    dispose();
  });

  it('falls back to the entity path for rows the delegate does not own', async () => {
    const { action, dispose } = createAction({
      canComplete: () => undefined,
      prepare: () => undefined,
    });

    await action.execute([currentEntity]);

    expect(mocks.delegatedMutateAsync).not.toHaveBeenCalled();
    expect(mocks.mutateAsync).toHaveBeenCalledOnce();
    dispose();
  });
});

describe('makeMarkDoneAction rows with nothing to acknowledge', () => {
  beforeEach(() => {
    mocks.mutateAsync.mockReset();
    mocks.delegatedMutateAsync.mockReset();
  });

  it('offers no done on a delegated row with only own work', async () => {
    const prepare = vi.fn();
    const ownWork = { type: 'document', id: 'own-work' } as EntityData;
    const delegate: MarkDoneDelegate = {
      canComplete: (entity) => entity.id !== 'own-work',
      prepare,
    };
    const { action, dispose } = createAction(delegate);

    expect(action.canExecute(ownWork)).toBe(false);
    expect(action.canExecute(currentEntity)).toBe(true);

    await action.execute([ownWork]);
    expect(prepare).not.toHaveBeenCalled();
    expect(mocks.mutateAsync).not.toHaveBeenCalled();

    // In a mixed selection only the completable row is sent.
    await action.execute([ownWork, currentEntity]);
    expect(prepare).toHaveBeenCalledWith([currentEntity]);
    dispose();
  });
});

describe('makeMarkDoneAction on a list that shows a row open', () => {
  const rows = ['yew', 'teak', 'spruce'].map(
    (id) => ({ type: 'email', id }) as EntityData
  );

  beforeEach(() => {
    mocks.mutateAsync.mockReset();
    mocks.mutateAsync.mockResolvedValue(undefined);
    mocks.delegatedMutateAsync.mockReset();
  });

  /**
   * A list like Home's with Yew open, after a row's menu has focused the row
   * it opened on. Without a preview, Home shows nothing open.
   */
  function createOpenRowList(menuRow: string, { preview = true } = {}) {
    const controller = createListController({
      items: () => rows,
      getKey: (entity) => entity.id,
    });
    const refocus = vi.fn(() => {
      controller.focus.set('yew', { reason: 'programmatic', force: true });
      controller.selection.setAnchor('yew');
    });
    const list = toEntityActionListState({
      controller,
      getEntity: (entity) => entity,
      openEntity: () => (preview ? { id: 'yew', refocus } : undefined),
    });
    controller.focus.set(menuRow, { reason: 'pointer', force: true });
    return { controller, list, refocus };
  }

  const variables = () =>
    mocks.mutateAsync.mock.calls[0]?.[0] as {
      restoreFocus?: () => void;
      navigateBack?: () => void;
      keepFocusOnUndo?: boolean;
    };

  /** Runs the mocked mutation's lifecycle, then undoes it from the stack. */
  async function commitThenUndo() {
    const mutationOptions = mocks.mutationOptionsFactory() as {
      onMutate: (input: ReturnType<typeof variables>) => unknown;
      mutationFn: (input: ReturnType<typeof variables>) => Promise<void>;
      onSuccess: (
        data: void,
        input: ReturnType<typeof variables>,
        context: unknown
      ) => void;
    };
    const context = mutationOptions.onMutate(variables());
    await mutationOptions.mutationFn(variables());
    mutationOptions.onSuccess(undefined, variables(), context);
    await mocks.pushUndo.mock.calls.at(-1)?.[0].undo();
  }

  it('leaves the open row, its preview and undo when the done takes another row', async () => {
    await createRoot(async (dispose) => {
      const { controller, list, refocus } = createOpenRowList('teak');
      const onNavigate = vi.fn();
      const { action, dispose: disposeAction } = createAction();

      await action.executeWithSoup([rows[1]], list, onNavigate);

      expect(onNavigate).not.toHaveBeenCalled();
      expect(refocus).toHaveBeenCalledOnce();
      expect(controller.focus.key()).toBe('yew');
      expect(variables().restoreFocus).toBeUndefined();
      expect(variables().navigateBack).toBeUndefined();

      vi.mocked(restoreSoupFocus).mockClear();
      await commitThenUndo();
      expect(restoreSoupFocus).not.toHaveBeenCalled();
      expect(controller.focus.key()).toBe('yew');
      disposeAction();
      dispose();
    });
  });

  it('moves on past a selection as before while Home shows no preview', async () => {
    await createRoot(async (dispose) => {
      const { controller, list, refocus } = createOpenRowList('yew', {
        preview: false,
      });
      controller.selection.select('teak');
      const onNavigate = vi.fn();
      const { action, dispose: disposeAction } = createAction();

      await action.executeWithSoup([rows[1]], list, onNavigate);

      expect(refocus).not.toHaveBeenCalled();
      expect(controller.focus.key()).toBe('spruce');
      expect(controller.selection.isSelected('teak')).toBe(false);
      expect(onNavigate).toHaveBeenCalledWith({
        actionId: 'mark-done',
        entity: rows[2],
      });
      disposeAction();
      dispose();
    });
  });

  it('moves on from the open row when the done takes it', async () => {
    await createRoot(async (dispose) => {
      const { controller, list, refocus } = createOpenRowList('yew');
      const onNavigate = vi.fn();
      const { action, dispose: disposeAction } = createAction();

      await action.executeWithSoup([rows[0]], list, onNavigate);

      expect(onNavigate).toHaveBeenCalledWith({
        actionId: 'mark-done',
        entity: rows[1],
      });
      expect(refocus).not.toHaveBeenCalled();
      expect(controller.focus.key()).toBe('teak');
      expect(variables().navigateBack).toBeTypeOf('function');

      vi.mocked(restoreSoupFocus).mockClear();
      await commitThenUndo();
      expect(restoreSoupFocus).toHaveBeenCalledWith('yew');
      disposeAction();
      dispose();
    });
  });

  it('leaves the open row on the delegated path a feed list uses', async () => {
    await createRoot(async (dispose) => {
      const { controller, list, refocus } = createOpenRowList('teak');
      const onNavigate = vi.fn();
      const prepared: PreparedMarkDone = {
        hide: vi.fn(() => vi.fn()),
        commit: vi.fn(async () => ({ undo: vi.fn(async () => {}) })),
      };
      const { action, dispose: disposeAction } = createAction({
        canComplete: () => true,
        prepare: () => prepared,
      });

      await action.executeWithSoup([rows[1]], list, onNavigate);

      expect(onNavigate).not.toHaveBeenCalled();
      expect(refocus).toHaveBeenCalledOnce();
      expect(controller.focus.key()).toBe('yew');
      expect(mocks.delegatedMutateAsync).toHaveBeenCalledWith(
        expect.objectContaining({
          restoreFocus: undefined,
          navigateBack: undefined,
          keepFocusOnUndo: true,
        })
      );

      const delegatedOptions = mocks.delegatedOptionsFactory() as {
        onMutate: (input: unknown) => unknown;
      };
      delegatedOptions.onMutate(mocks.delegatedMutateAsync.mock.calls[0]?.[0]);
      vi.mocked(restoreSoupFocus).mockClear();
      mocks.pushUndo.mock.calls.at(-1)?.[0].onUndone?.();
      expect(restoreSoupFocus).not.toHaveBeenCalled();
      expect(controller.focus.key()).toBe('yew');
      disposeAction();
      dispose();
    });
  });

  /**
   * A touch list with Yew open whose swiped row, Teak, folds before the done
   * applies; `openDuringFold` is what the list shows once it has folded.
   */
  function createFoldingList(openDuringFold: string | undefined) {
    const controller = createListController({
      items: () => rows,
      getKey: (entity) => entity.id,
    });
    let openId: string | undefined = 'yew';
    const refocus = vi.fn();
    const list = toEntityActionListState({
      controller,
      getEntity: (entity) => entity,
      openEntity: () =>
        openId === undefined ? undefined : { id: openId, refocus },
      collapse: {
        enabled: () => true,
        run: async () => {
          openId = openDuringFold;
        },
      },
    });
    controller.focus.set('teak', { reason: 'pointer', force: true });
    return { controller, list, refocus };
  }

  it('moves on when the row it takes opens while its row folds', async () => {
    await createRoot(async (dispose) => {
      const { controller, list, refocus } = createFoldingList('teak');
      const onNavigate = vi.fn();
      const { action, dispose: disposeAction } = createAction();

      await action.executeWithSoup([rows[1]], list, onNavigate);

      expect(refocus).not.toHaveBeenCalled();
      expect(controller.focus.key()).toBe('spruce');
      expect(onNavigate).toHaveBeenCalledWith({
        actionId: 'mark-done',
        entity: rows[2],
      });
      disposeAction();
      dispose();
    });
  });

  it('opens nothing when the preview closes while the row folds', async () => {
    await createRoot(async (dispose) => {
      const { list } = createFoldingList(undefined);
      const onNavigate = vi.fn();
      const { action, dispose: disposeAction } = createAction();

      await action.executeWithSoup([rows[1]], list, onNavigate);

      expect(onNavigate).not.toHaveBeenCalled();
      expect(variables().keepFocusOnUndo).toBe(true);
      disposeAction();
      dispose();
    });
  });

  /**
   * A list with Yew open whose done takes Yew's row away, as Home's and
   * Mail's do. An Undo lists the row again only once the list's queries hear
   * of it, after the Undo returns; `relist` is that moment.
   */
  /** Yew's row key carries its group, as a grouped list's keys do. */
  async function markOpenRowDoneThenUndo(yewGroup = 'today') {
    const [listed, setListed] = createSignal(rows);
    const [group, setGroup] = createSignal(yewGroup);
    const controller = createListController({
      items: listed,
      getKey: (entity) =>
        entity.id === 'yew' ? `${group()}:${entity.id}` : entity.id,
    });
    const onFocus = vi.fn();
    const list = toEntityActionListState({
      controller,
      getEntity: (entity) => entity,
      onFocus,
      openEntity: () => ({ id: 'yew', refocus: vi.fn() }),
    });
    controller.focus.set(`${yewGroup}:yew`, { reason: 'pointer', force: true });
    const onNavigate = vi.fn();
    const { action, dispose } = createAction();

    await action.executeWithSoup([rows[0]], list, onNavigate);
    setListed(rows.slice(1));
    expect(controller.focus.key()).toBe('teak');
    onFocus.mockClear();
    onNavigate.mockClear();
    await commitThenUndo();
    return {
      controller,
      onFocus,
      onNavigate,
      relist: (inGroup = yewGroup) => {
        setGroup(inGroup);
        setListed(rows);
      },
      dispose,
    };
  }

  it('puts the cursor back on the restored row once the list shows it again', async () => {
    await createRoot(async (dispose) => {
      const { controller, onFocus, onNavigate, relist, ...done } =
        await markOpenRowDoneThenUndo();

      expect(onNavigate).toHaveBeenCalledWith({
        actionId: 'mark-done',
        entity: rows[0],
      });
      expect(controller.focus.key()).toBe('teak');

      relist();
      await vi.waitFor(() => expect(controller.focus.key()).toBe('today:yew'));
      expect(onFocus).toHaveBeenCalledWith(
        expect.objectContaining({ key: 'today:yew', entity: rows[0] })
      );
      done.dispose();
      dispose();
    });
  });

  it('leaves a cursor moved before the restored row is listed again', async () => {
    await createRoot(async (dispose) => {
      const { controller, onFocus, relist, ...done } =
        await markOpenRowDoneThenUndo();

      controller.focus.set('spruce', { reason: 'keyboard' });
      relist();
      await new Promise((resolve) => setTimeout(resolve, 0));
      expect(controller.focus.key()).toBe('spruce');
      expect(onFocus).not.toHaveBeenCalledWith(
        expect.objectContaining({ key: 'today:yew' })
      );
      done.dispose();
      dispose();
    });
  });

  it('finds a restored row that comes back under another group', async () => {
    await createRoot(async (dispose) => {
      const { controller, relist, ...done } = await markOpenRowDoneThenUndo();

      relist('earlier');
      await vi.waitFor(() =>
        expect(controller.focus.key()).toBe('earlier:yew')
      );
      done.dispose();
      dispose();
    });
  });

  it('leaves a cursor moved away and back before the row is listed again', async () => {
    await createRoot(async (dispose) => {
      const { controller, relist, ...done } = await markOpenRowDoneThenUndo();

      controller.focus.set('spruce', { reason: 'keyboard' });
      controller.focus.set('teak', { reason: 'keyboard' });
      relist();
      await new Promise((resolve) => setTimeout(resolve, 0));
      expect(controller.focus.key()).toBe('teak');
      done.dispose();
      dispose();
    });
  });

  it('stops waiting for a restored row the list never shows again', async () => {
    vi.useFakeTimers();
    try {
      await createRoot(async (dispose) => {
        const { controller, relist, ...done } = await markOpenRowDoneThenUndo();

        await vi.advanceTimersByTimeAsync(2_000);
        relist();
        await vi.advanceTimersByTimeAsync(0);
        expect(controller.focus.key()).toBe('teak');
        done.dispose();
        dispose();
      });
    } finally {
      vi.useRealTimers();
    }
  });

  it('starts a Shift selection from the open row after a done takes a selected row', async () => {
    await createRoot(async (dispose) => {
      const { controller, list } = createOpenRowList('spruce');
      controller.selection.select('spruce');
      const { action, dispose: disposeAction } = createAction();

      await action.executeWithSoup([rows[2]], list);
      expect(controller.selection.isSelected('spruce')).toBe(false);
      expect(controller.focus.key()).toBe('yew');
      expect(controller.selection.anchor()).toBe('yew');
      disposeAction();
      dispose();
    });
  });

  it('keeps a selection the done leaves alone and clears one it takes', async () => {
    await createRoot(async (dispose) => {
      const { controller, list } = createOpenRowList('teak');
      controller.selection.select('spruce');
      const { action, dispose: disposeAction } = createAction();

      await action.executeWithSoup([rows[1]], list);
      expect(controller.selection.isSelected('spruce')).toBe(true);

      await action.executeWithSoup([rows[2]], list);
      expect(controller.selection.isSelected('spruce')).toBe(false);
      disposeAction();
      dispose();
    });
  });
});
