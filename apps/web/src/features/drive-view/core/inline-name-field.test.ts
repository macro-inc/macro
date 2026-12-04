import { simulate, step } from '@macro-inc/machine';
import { describe, expect, it } from 'vitest';
import {
  INLINE_NAME_FIELD_INITIAL,
  type InlineNameFieldEvent,
  type InlineNameFieldState,
  inlineNameFieldDef,
} from './inline-name-field';

const SETTLING = INLINE_NAME_FIELD_INITIAL;
const EDITING: InlineNameFieldState = { t: 'editing' };
const COMMITTING: InlineNameFieldState = { t: 'committing' };
const CLOSED: InlineNameFieldState = { t: 'closed' };

const enter = (name: string, disabled = false): InlineNameFieldEvent => ({
  t: 'enter',
  name,
  disabled,
});
const blur = (name: string, disabled = false): InlineNameFieldEvent => ({
  t: 'blur',
  name,
  disabled,
});
const ESCAPE: InlineNameFieldEvent = { t: 'escape' };
const SETTLED: InlineNameFieldEvent = { t: 'settled' };
const WRITE_SETTLED: InlineNameFieldEvent = { t: 'write-settled' };

describe('settling', () => {
  it('takes focus back on a blur instead of committing, in a fresh window', () => {
    const result = step(inlineNameFieldDef, SETTLING, blur('Notes'));
    expect(result?.state).toBe(SETTLING);
    expect(result?.commands).toEqual([{ t: 'select-name' }]);
  });

  it('starts editing once the window passes', () => {
    expect(step(inlineNameFieldDef, SETTLING, SETTLED)?.state).toEqual(EDITING);
  });

  it('commits on Enter before the window passes', () => {
    expect(step(inlineNameFieldDef, SETTLING, enter('Notes'))).toEqual({
      state: COMMITTING,
      commands: [{ t: 'write', name: 'Notes' }],
    });
  });
});

describe('editing', () => {
  it('commits the name on Enter or blur', () => {
    for (const event of [enter('Notes'), blur('Notes')]) {
      expect(step(inlineNameFieldDef, EDITING, event)).toEqual({
        state: COMMITTING,
        commands: [{ t: 'write', name: 'Notes' }],
      });
    }
  });

  it('cancels an empty name instead of writing it', () => {
    expect(step(inlineNameFieldDef, EDITING, blur(''))).toEqual({
      state: CLOSED,
      commands: [{ t: 'cancel' }],
    });
  });

  it('cancels on Escape', () => {
    expect(step(inlineNameFieldDef, EDITING, ESCAPE)).toEqual({
      state: CLOSED,
      commands: [{ t: 'cancel' }],
    });
  });

  it('ignores a commit while its owner holds the field', () => {
    expect(
      step(inlineNameFieldDef, EDITING, enter('Notes', true))
    ).toBeUndefined();
    expect(step(inlineNameFieldDef, EDITING, blur('', true))).toBeUndefined();
  });
});

describe('committing', () => {
  it('ignores Enter, Escape and blur while the write runs', () => {
    for (const event of [enter('Notes'), blur('Notes'), ESCAPE, SETTLED]) {
      expect(step(inlineNameFieldDef, COMMITTING, event)).toBeUndefined();
    }
  });

  it('hands the field back, focused, when the write ends with it open', () => {
    expect(step(inlineNameFieldDef, COMMITTING, WRITE_SETTLED)).toEqual({
      state: EDITING,
      commands: [{ t: 'focus' }],
    });
  });
});

describe('closed', () => {
  it('ignores everything', () => {
    for (const event of [
      enter('Notes'),
      blur('Notes'),
      ESCAPE,
      SETTLED,
      WRITE_SETTLED,
    ]) {
      expect(step(inlineNameFieldDef, CLOSED, event)).toBeUndefined();
    }
  });
});

describe('sequences', () => {
  it('retries a failed write with Enter, then a blur during it does nothing', () => {
    const run = simulate(inlineNameFieldDef, SETTLING, [
      SETTLED,
      enter('Notes'),
      WRITE_SETTLED,
      enter('Notes 2'),
      blur('Notes 2'),
    ]);
    expect(run.state).toEqual(COMMITTING);
    expect(run.commands).toEqual([
      { t: 'write', name: 'Notes' },
      { t: 'focus' },
      { t: 'write', name: 'Notes 2' },
    ]);
  });
});
