import { fireAndForget } from '@core/util/fireAndForget';
import { createSolidMachine } from '@macro-inc/machine/solid';
import { type Accessor, onCleanup, untrack } from 'solid-js';
import { match } from 'ts-pattern';
import {
  INLINE_EDIT_IDLE,
  type InlineEditCommand,
  type InlineEditEvent,
  type InlineEditState,
  type InlineFolderCreateTarget,
  type InlineRenameTarget,
  inlineEditDef,
  openInlineField,
} from '../core/drive-inline-edit';

export type {
  InlineFolderCreateTarget,
  InlineRenameTarget,
} from '../core/drive-inline-edit';

type CommitRequest = {
  operation: () => Promise<boolean>;
  resolve: (saved: boolean) => void;
  reject: (error: unknown) => void;
};

export type DriveInlineEditState = {
  renaming: Accessor<InlineRenameTarget | undefined>;
  creatingFolder: Accessor<InlineFolderCreateTarget | undefined>;
  isEditing: Accessor<boolean>;
  isPending: Accessor<boolean>;
  startRename: (target: InlineRenameTarget) => void;
  cancelRename: () => void;
  startCreateFolder: (target: InlineFolderCreateTarget) => void;
  cancelCreateFolder: () => void;
  /** Closes whichever field is open, unless its name is being written. */
  cancelAll: () => void;
  /**
   * Writes the open field's name. A write that saves (resolves true) closes
   * the field; one that fails (resolves false or rejects, which rethrows)
   * leaves it open with its text for another try, unless Drive moved to
   * another tab or folder while it ran, which closes it. Writes nothing,
   * resolving false, without an open field or while a write is in flight.
   */
  runCommit: (operation: () => Promise<boolean>) => Promise<boolean>;
};

/**
 * Runner for the inline edit machine (`core/drive-inline-edit.ts`), so at
 * most one inline text field is active across Drive's surfaces. It owns the
 * write and the visit it started on; every decision is the machine's.
 */
export function createDriveInlineEdit(options: {
  /**
   * A new value each time Drive moves to another tab or folder, back to an
   * earlier one included.
   */
  visit: Accessor<unknown>;
}): DriveInlineEditState {
  // Each runCommit waits here until the machine takes or ignores its commit,
  // which can come later than the call while another event is being handled.
  const requests = new Map<number, CommitRequest>();
  let nextRequestId = 0;
  // A disposed machine takes no events, so nothing would answer a request.
  let disposed = false;
  onCleanup(() => {
    disposed = true;
    for (const request of requests.values()) request.resolve(false);
    requests.clear();
  });

  const write = async (request: CommitRequest) => {
    const visit = untrack(options.visit);
    let saved = false;
    try {
      saved = await request.operation();
      request.resolve(saved);
    } catch (error) {
      request.reject(error);
    } finally {
      machine.dispatch({
        t: 'commit-settled',
        saved,
        movedAway: untrack(options.visit) !== visit,
      });
    }
  };

  const machine = createSolidMachine<
    InlineEditState,
    InlineEditEvent,
    InlineEditCommand
  >({
    initial: INLINE_EDIT_IDLE,
    def: inlineEditDef,
    inspect: (_state, event, result) => {
      if (event.t !== 'commit' || result !== 'ignored') return;
      requests.get(event.id)?.resolve(false);
      requests.delete(event.id);
    },
    execute: (command) => {
      match(command)
        .with({ t: 'write' }, ({ id }) => {
          const request = requests.get(id);
          requests.delete(id);
          if (request) fireAndForget(write(request), 'drive-inline-edit');
        })
        .exhaustive();
    },
  });
  const field = () => openInlineField(machine.state());

  return {
    renaming: () => {
      const current = field();
      return current?.t === 'renaming' ? current.target : undefined;
    },
    creatingFolder: () => {
      const current = field();
      return current?.t === 'creatingFolder' ? current.target : undefined;
    },
    isEditing: () => machine.state().t !== 'idle',
    isPending: () => machine.state().t === 'committing',

    startRename: (target) => machine.dispatch({ t: 'start-rename', target }),
    cancelRename: () => machine.dispatch({ t: 'cancel-rename' }),
    startCreateFolder: (target) =>
      machine.dispatch({ t: 'start-create-folder', target }),
    cancelCreateFolder: () => machine.dispatch({ t: 'cancel-create-folder' }),
    cancelAll: () => machine.dispatch({ t: 'cancel-all' }),

    runCommit: (operation) =>
      new Promise<boolean>((resolve, reject) => {
        if (disposed) {
          resolve(false);
          return;
        }
        const id = nextRequestId++;
        requests.set(id, { operation, resolve, reject });
        machine.dispatch({ t: 'commit', id });
      }),
  };
}
