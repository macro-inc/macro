import { type Accessor, createSignal, untrack } from 'solid-js';

export type InlineRenameTarget = {
  id: string;
  name: string;
  isFolder: boolean;
  /** Which surface initiated the rename so only that instance mounts an input. */
  surface: 'sidebar' | 'list' | 'grid' | 'columns';
};

export type InlineFolderCreateTarget = {
  parentId: string | null;
  surface: 'sidebar' | 'list' | 'grid' | 'columns';
};

/**
 * The one inline field open across Drive, if any. `committing` is true while
 * its name is being written; the field stays open until the write succeeds.
 */
type InlineEdit =
  | { kind: 'idle' }
  | { kind: 'renaming'; target: InlineRenameTarget; committing: boolean }
  | {
      kind: 'creatingFolder';
      target: InlineFolderCreateTarget;
      committing: boolean;
    };

const IDLE: InlineEdit = { kind: 'idle' };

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
 * Coordinates inline rename and inline folder creation across Drive surfaces
 * so at most one inline text field is active at a time.
 */
export function createDriveInlineEdit(options: {
  /**
   * A new value each time Drive moves to another tab or folder, back to an
   * earlier one included.
   */
  visit: Accessor<unknown>;
}): DriveInlineEditState {
  const [edit, setEdit] = createSignal<InlineEdit>(IDLE);

  const isPending = () => {
    const current = edit();
    return current.kind !== 'idle' && current.committing;
  };

  // Every change but a write's own goes through here: none while one is in
  // flight.
  const change = (next: (current: InlineEdit) => InlineEdit) => {
    if (isPending()) return;
    setEdit(next);
  };

  const setCommitting = (committing: boolean) =>
    setEdit((current) =>
      current.kind === 'idle' ? current : { ...current, committing }
    );

  return {
    renaming: () => {
      const current = edit();
      return current.kind === 'renaming' ? current.target : undefined;
    },
    creatingFolder: () => {
      const current = edit();
      return current.kind === 'creatingFolder' ? current.target : undefined;
    },
    isEditing: () => edit().kind !== 'idle',
    isPending,

    startRename: (target) =>
      change(() => ({ kind: 'renaming', target, committing: false })),
    cancelRename: () =>
      change((current) => (current.kind === 'renaming' ? IDLE : current)),
    startCreateFolder: (target) =>
      change(() => ({ kind: 'creatingFolder', target, committing: false })),
    cancelCreateFolder: () =>
      change((current) => (current.kind === 'creatingFolder' ? IDLE : current)),
    cancelAll: () => change(() => IDLE),

    runCommit: async (operation) => {
      if (edit().kind === 'idle' || isPending()) return false;
      const visit = untrack(options.visit);
      setCommitting(true);
      let saved = false;
      try {
        saved = await operation();
        return saved;
      } finally {
        // A field left behind by a move elsewhere has nothing to retry: it
        // would write into the folder it was started in.
        if (saved || untrack(options.visit) !== visit) setEdit(IDLE);
        else setCommitting(false);
      }
    },
  };
}
