import type { MachineDef, Transition } from '@macro-inc/machine';
import { match } from 'ts-pattern';

/**
 * The touch item sheet's modes as a state machine: its action list, or its
 * rename form, idle or saving.
 *
 * Pure: no Solid, no writes. The sheet runs the save in the `saving` state's
 * scope and reports how it ended; leaving `saving` drops a late answer.
 *
 * Lifecycle:  actions → renaming → saving → actions (saved, closing the
 *             sheet) | renaming (failed)
 *
 * A rename belongs to the opening of the sheet it started in (`opening`, a
 * new token each time the sheet opens or moves to another item). The sheet
 * shows its actions for any rename from an earlier opening, and events carry
 * the current opening so a stale rename or save never acts on a new one. The
 * draft name is the sheet's, not a state's: it changes on every key.
 */

export type DriveItemSheetState<TEntity> =
  | { readonly t: 'actions' }
  | { readonly t: 'renaming'; readonly opening: object }
  | {
      readonly t: 'saving';
      readonly opening: object;
      readonly entity: TEntity;
      readonly name: string;
    };

export type DriveItemSheetEvent<TEntity> =
  | { readonly t: 'start-rename'; readonly opening: object }
  | { readonly t: 'cancel' }
  | {
      readonly t: 'submit';
      /** The sheet's opening the form was submitted in. */
      readonly opening: object | undefined;
      readonly entity: TEntity;
      /** The entity's current name; saving it unchanged only closes the form. */
      readonly currentName: string;
      /** The draft, trimmed. */
      readonly name: string;
    }
  | {
      readonly t: 'save-settled';
      readonly saved: boolean;
      /** The sheet's opening when the save ended. */
      readonly opening: object | undefined;
    };

export type DriveItemSheetCommand = { readonly t: 'close-sheet' };

type State<TEntity> = DriveItemSheetState<TEntity>;
type Result<TEntity> =
  | Transition<State<TEntity>, DriveItemSheetCommand>
  | undefined;

export const ITEM_SHEET_ACTIONS = { t: 'actions' } as const;

/** The mode the sheet shows for its current opening. */
export function currentSheetMode<TEntity>(
  s: State<TEntity>,
  opening: object | undefined
): State<TEntity> {
  return s.t === 'actions' || s.opening === opening ? s : ITEM_SHEET_ACTIONS;
}

function startRename<TEntity>(opening: object): Result<TEntity> {
  return { state: { t: 'renaming', opening } };
}

/** The drive item sheet's transitions, for an entity type of the caller's. */
export function driveItemSheetDef<TEntity>(): MachineDef<
  State<TEntity>,
  DriveItemSheetEvent<TEntity>,
  DriveItemSheetCommand
> {
  return {
    actions: {
      on: (_s, e) =>
        match(e)
          .with({ t: 'start-rename' }, (e) => startRename<TEntity>(e.opening))
          .with(
            { t: 'cancel' },
            { t: 'submit' },
            { t: 'save-settled' },
            () => undefined
          )
          .exhaustive(),
    },
    renaming: {
      on: (s, e) =>
        match(e)
          .with({ t: 'start-rename' }, (e) =>
            e.opening === s.opening
              ? undefined
              : startRename<TEntity>(e.opening)
          )
          .with({ t: 'cancel' }, () => ({ state: ITEM_SHEET_ACTIONS }))
          .with({ t: 'submit' }, (e): Result<TEntity> => {
            // A form from an earlier opening is not on screen.
            if (e.opening !== s.opening) return undefined;
            if (!e.name || e.name === e.currentName)
              return { state: ITEM_SHEET_ACTIONS };
            return {
              state: {
                t: 'saving',
                opening: s.opening,
                entity: e.entity,
                name: e.name,
              },
            };
          })
          .with({ t: 'save-settled' }, () => undefined)
          .exhaustive(),
    },
    saving: {
      on: (s, e) =>
        match(e)
          // Only a new opening abandons the save; its answer is dropped.
          .with({ t: 'start-rename' }, (e) =>
            e.opening === s.opening
              ? undefined
              : startRename<TEntity>(e.opening)
          )
          .with({ t: 'save-settled' }, (e): Result<TEntity> => {
            // The sheet was dismissed or moved on: leave it alone.
            if (e.opening !== s.opening) return { state: ITEM_SHEET_ACTIONS };
            if (!e.saved)
              return { state: { t: 'renaming', opening: s.opening } };
            return {
              state: ITEM_SHEET_ACTIONS,
              commands: [{ t: 'close-sheet' }],
            };
          })
          .with({ t: 'cancel' }, { t: 'submit' }, () => undefined)
          .exhaustive(),
    },
  };
}
