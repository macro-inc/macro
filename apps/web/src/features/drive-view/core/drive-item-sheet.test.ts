import { simulate, step } from '@macro-inc/machine';
import { describe, expect, it } from 'vitest';
import {
  currentSheetMode,
  type DriveItemSheetEvent,
  type DriveItemSheetState,
  driveItemSheetDef,
  ITEM_SHEET_ACTIONS,
} from './drive-item-sheet';

type Item = { id: string; name: string };
type State = DriveItemSheetState<Item>;
type Event = DriveItemSheetEvent<Item>;

const DEF = driveItemSheetDef<Item>();
const ITEM: Item = { id: 'd1', name: 'Notes.md' };
const FIRST = { entityId: 'd1' };
const SECOND = { entityId: 'd1' };

const renaming = (opening: object): State => ({ t: 'renaming', opening });
const saving = (opening: object, name = 'Plan.md'): State => ({
  t: 'saving',
  opening,
  entity: ITEM,
  name,
});
const submit = (name: string, opening: object = FIRST): Event => ({
  t: 'submit',
  opening,
  entity: ITEM,
  currentName: ITEM.name,
  name,
});
/** The save ended with the sheet at `opening`; `undefined` once dismissed. */
const settledAt = (saved: boolean, opening: object | undefined): Event => ({
  t: 'save-settled',
  saved,
  opening,
});
const settled = (saved: boolean): Event => settledAt(saved, FIRST);

describe('renaming', () => {
  it('opens the form for the opening it started in', () => {
    expect(
      step(DEF, ITEM_SHEET_ACTIONS, { t: 'start-rename', opening: FIRST })
        ?.state
    ).toEqual(renaming(FIRST));
  });

  it('closes the form on cancel, or on a blank or unchanged name', () => {
    expect(step(DEF, renaming(FIRST), { t: 'cancel' })?.state).toBe(
      ITEM_SHEET_ACTIONS
    );
    expect(step(DEF, renaming(FIRST), submit(''))?.state).toBe(
      ITEM_SHEET_ACTIONS
    );
    expect(step(DEF, renaming(FIRST), submit(ITEM.name))?.state).toBe(
      ITEM_SHEET_ACTIONS
    );
  });

  it('saves a new name', () => {
    expect(step(DEF, renaming(FIRST), submit('Plan.md'))?.state).toEqual(
      saving(FIRST)
    );
  });

  it('ignores a form submitted from an earlier opening', () => {
    expect(
      step(DEF, renaming(FIRST), submit('Plan.md', SECOND))
    ).toBeUndefined();
  });
});

describe('saving', () => {
  it('holds cancel and a second submit while the save runs', () => {
    expect(step(DEF, saving(FIRST), { t: 'cancel' })).toBeUndefined();
    expect(step(DEF, saving(FIRST), submit('Other.md'))).toBeUndefined();
  });

  it('closes the sheet once the name is saved', () => {
    expect(step(DEF, saving(FIRST), settled(true))).toEqual({
      state: ITEM_SHEET_ACTIONS,
      commands: [{ t: 'close-sheet' }],
    });
  });

  it('returns to the form when the save fails, for another try', () => {
    expect(step(DEF, saving(FIRST), settled(false))?.state).toEqual(
      renaming(FIRST)
    );
  });

  it('leaves a sheet dismissed or moved on alone when the save ends', () => {
    for (const opening of [undefined, SECOND]) {
      for (const saved of [true, false]) {
        const result = step(DEF, saving(FIRST), settledAt(saved, opening));
        expect(result?.state).toBe(ITEM_SHEET_ACTIONS);
        expect(result?.commands).toBeUndefined();
      }
    }
  });

  it('lets a new opening start its own rename, dropping the old save', () => {
    expect(
      step(DEF, saving(FIRST), { t: 'start-rename', opening: SECOND })?.state
    ).toEqual(renaming(SECOND));
    expect(
      step(DEF, saving(FIRST), { t: 'start-rename', opening: FIRST })
    ).toBeUndefined();
  });
});

describe('currentSheetMode', () => {
  it('shows the actions for a form from an earlier opening', () => {
    expect(currentSheetMode(renaming(FIRST), FIRST)).toEqual(renaming(FIRST));
    expect(currentSheetMode(renaming(FIRST), SECOND)).toBe(ITEM_SHEET_ACTIONS);
    expect(currentSheetMode(saving(FIRST), undefined)).toBe(ITEM_SHEET_ACTIONS);
  });
});

describe('sequences', () => {
  it('fails, retries and saves, closing the sheet once', () => {
    const run = simulate(DEF, ITEM_SHEET_ACTIONS, [
      { t: 'start-rename', opening: FIRST },
      submit('Plan.md'),
      settled(false),
      submit('Plan 2.md'),
      settled(true),
    ]);
    expect(run.state).toBe(ITEM_SHEET_ACTIONS);
    expect(run.commands).toEqual([{ t: 'close-sheet' }]);
  });
});
