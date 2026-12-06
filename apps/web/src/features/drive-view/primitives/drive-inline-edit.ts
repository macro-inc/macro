import { createSolidMachine } from '@macro-inc/machine/solid';
import * as Deferred from 'effect/Deferred';
import * as Effect from 'effect/Effect';
import * as Exit from 'effect/Exit';
import * as Layer from 'effect/Layer';
import { type Accessor, untrack } from 'solid-js';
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
import { createDriveRuntime } from './drive-runtime';

export type {
  InlineFolderCreateTarget,
  InlineRenameTarget,
} from '../core/drive-inline-edit';

type CommitRequest = {
  operation: () => Promise<boolean>;
  /** The write's answer: saved or not, or what it rejected with. */
  answer: Deferred.Deferred<boolean, unknown>;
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
  // Each runCommit waits on its request until the machine takes or ignores
  // its commit, which can come later than the call while another event is
  // being handled. Closing Drive interrupts every caller still waiting, which
  // answers false: a disposed machine takes no events, so nothing else would.
  const runtime = createDriveRuntime(Layer.empty);
  const requests = new Map<number, CommitRequest>();
  let nextRequestId = 0;

  // Runs to the end once started, so the machine always hears how it went.
  const write = (request: CommitRequest) =>
    Effect.gen(function* () {
      const visit = untrack(options.visit);
      const exit = yield* Effect.exit(
        Effect.tryPromise({
          try: () => request.operation(),
          catch: (cause) => cause,
        })
      );
      yield* Deferred.done(request.answer, exit);
      // Drive closed meanwhile: the machine and `visit` went with it.
      if (runtime.isDisposed()) return;
      machine.dispatch({
        t: 'commit-settled',
        saved: Exit.isSuccess(exit) && exit.value,
        movedAway: untrack(options.visit) !== visit,
      });
    }).pipe(Effect.uninterruptible);

  const machine = createSolidMachine<
    InlineEditState,
    InlineEditEvent,
    InlineEditCommand
  >({
    initial: INLINE_EDIT_IDLE,
    def: inlineEditDef,
    inspect: (_state, event, result) => {
      if (event.t !== 'commit' || result !== 'ignored') return;
      const request = requests.get(event.id);
      requests.delete(event.id);
      if (request) Deferred.doneUnsafe(request.answer, Exit.succeed(false));
    },
    execute: (command) => {
      match(command)
        .with({ t: 'write' }, ({ id }) => {
          const request = requests.get(id);
          requests.delete(id);
          if (request) runtime.fork(write(request));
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

    runCommit: (operation) => {
      if (runtime.isDisposed()) return Promise.resolve(false);
      const id = nextRequestId++;
      const answer = Deferred.makeUnsafe<boolean, unknown>();
      requests.set(id, { operation, answer });
      machine.dispatch({ t: 'commit', id });
      return runtime.runOr(Deferred.await(answer), false);
    },
  };
}
