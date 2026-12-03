import type { MachineDef, Transition } from '@macro-inc/machine';
import { match } from 'ts-pattern';

/**
 * The one inline name field open across Drive, as a state machine.
 *
 * Pure: no Solid, no writes. An accepted commit asks for its write; the
 * runner in `primitives/drive-inline-edit.ts` runs it and tells the machine
 * how it ended, and whether Drive moved to another tab or folder while it ran.
 *
 * Lifecycle:  idle → renaming | creatingFolder → committing → idle
 *
 * A field stays open until its name is written: a write that fails hands it
 * back for another try. While a write is in flight nothing else opens or
 * closes a field.
 */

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

/** An open field: a rename, or a new folder's name. */
export type InlineField =
  | { readonly t: 'renaming'; readonly target: InlineRenameTarget }
  | { readonly t: 'creatingFolder'; readonly target: InlineFolderCreateTarget };

export type InlineEditState =
  | { readonly t: 'idle' }
  | InlineField
  /** The field's name is being written; it stays open until that ends. */
  | { readonly t: 'committing'; readonly field: InlineField };

export type InlineEditEvent =
  | { readonly t: 'start-rename'; readonly target: InlineRenameTarget }
  | {
      readonly t: 'start-create-folder';
      readonly target: InlineFolderCreateTarget;
    }
  | { readonly t: 'cancel-rename' }
  | { readonly t: 'cancel-create-folder' }
  /** Close whichever field is open. */
  | { readonly t: 'cancel-all' }
  /** Write the open field's name; `id` names the write that starts. */
  | { readonly t: 'commit'; readonly id: number }
  /**
   * The write ended. `movedAway`: Drive moved to another tab or folder while
   * it ran, so a failed field has nothing to retry: it would write into the
   * folder it was started in.
   */
  | {
      readonly t: 'commit-settled';
      readonly saved: boolean;
      readonly movedAway: boolean;
    };

/** Start the write the accepted commit named. */
export type InlineEditCommand = { readonly t: 'write'; readonly id: number };

export const INLINE_EDIT_IDLE: InlineEditState = { t: 'idle' };

type Result = Transition<InlineEditState, InlineEditCommand> | undefined;

const to = (state: InlineEditState): Result => ({ state });

/** Open fields take every event but a write's end. */
const onOpen = (
  s: Extract<InlineEditState, InlineField>,
  e: InlineEditEvent
): Result =>
  match(e)
    .with({ t: 'start-rename' }, (e) => to({ t: 'renaming', target: e.target }))
    .with({ t: 'start-create-folder' }, (e) =>
      to({ t: 'creatingFolder', target: e.target })
    )
    .with({ t: 'cancel-rename' }, () =>
      s.t === 'renaming' ? to(INLINE_EDIT_IDLE) : undefined
    )
    .with({ t: 'cancel-create-folder' }, () =>
      s.t === 'creatingFolder' ? to(INLINE_EDIT_IDLE) : undefined
    )
    .with({ t: 'cancel-all' }, () => to(INLINE_EDIT_IDLE))
    .with(
      { t: 'commit' },
      (e): Result => ({
        state: { t: 'committing', field: s },
        commands: [{ t: 'write', id: e.id }],
      })
    )
    .with({ t: 'commit-settled' }, () => undefined)
    .exhaustive();

export const inlineEditDef: MachineDef<
  InlineEditState,
  InlineEditEvent,
  InlineEditCommand
> = {
  idle: {
    on: (_s, e) =>
      match(e)
        .with({ t: 'start-rename' }, (e) =>
          to({ t: 'renaming', target: e.target })
        )
        .with({ t: 'start-create-folder' }, (e) =>
          to({ t: 'creatingFolder', target: e.target })
        )
        .with(
          { t: 'cancel-rename' },
          { t: 'cancel-create-folder' },
          { t: 'cancel-all' },
          { t: 'commit' },
          { t: 'commit-settled' },
          () => undefined
        )
        .exhaustive(),
  },
  renaming: { on: onOpen },
  creatingFolder: { on: onOpen },
  committing: {
    on: (s, e) =>
      match(e)
        .with({ t: 'commit-settled' }, (e) =>
          e.saved || e.movedAway ? to(INLINE_EDIT_IDLE) : to(s.field)
        )
        .with(
          { t: 'start-rename' },
          { t: 'start-create-folder' },
          { t: 'cancel-rename' },
          { t: 'cancel-create-folder' },
          { t: 'cancel-all' },
          { t: 'commit' },
          () => undefined
        )
        .exhaustive(),
  },
};

/** The open field, whether or not its name is being written. */
export function openInlineField(s: InlineEditState): InlineField | undefined {
  return match(s)
    .with({ t: 'idle' }, () => undefined)
    .with({ t: 'committing' }, (s) => s.field)
    .with({ t: 'renaming' }, { t: 'creatingFolder' }, (s) => s)
    .exhaustive();
}
