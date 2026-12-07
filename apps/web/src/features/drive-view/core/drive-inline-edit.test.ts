import { simulate, step } from '@macro-inc/machine';
import { describe, expect, it } from 'vitest';
import {
  INLINE_EDIT_IDLE,
  type InlineEditEvent,
  type InlineEditState,
  type InlineField,
  inlineEditDef,
  openInlineField,
} from './drive-inline-edit';

const RENAME: InlineField = {
  t: 'renaming',
  target: { id: 'd1', name: 'Doc.md', isFolder: false, surface: 'list' },
};
const CREATE: InlineField = {
  t: 'creatingFolder',
  target: { parentId: null, surface: 'sidebar' },
};
const committing = (field: InlineField): InlineEditState => ({
  t: 'committing',
  field,
});

const startRename: InlineEditEvent = {
  t: 'start-rename',
  target: RENAME.target,
};
const startCreate: InlineEditEvent = {
  t: 'start-create-folder',
  target: CREATE.target,
};
const COMMIT: InlineEditEvent = { t: 'commit', id: 7 };
const settled = (saved: boolean, movedAway = false): InlineEditEvent => ({
  t: 'commit-settled',
  saved,
  movedAway,
});

describe('opening a field', () => {
  it('opens a rename or a new folder from idle', () => {
    expect(step(inlineEditDef, INLINE_EDIT_IDLE, startRename)?.state).toEqual(
      RENAME
    );
    expect(step(inlineEditDef, INLINE_EDIT_IDLE, startCreate)?.state).toEqual(
      CREATE
    );
  });

  it('lets a new field replace the open one: one field at a time', () => {
    expect(step(inlineEditDef, RENAME, startCreate)?.state).toEqual(CREATE);
    expect(step(inlineEditDef, CREATE, startRename)?.state).toEqual(RENAME);
  });
});

describe('closing a field', () => {
  it('closes only the kind of field each cancel names', () => {
    expect(
      step(inlineEditDef, RENAME, { t: 'cancel-create-folder' })
    ).toBeUndefined();
    expect(step(inlineEditDef, CREATE, { t: 'cancel-rename' })).toBeUndefined();
    expect(step(inlineEditDef, RENAME, { t: 'cancel-rename' })?.state).toEqual(
      INLINE_EDIT_IDLE
    );
    expect(
      step(inlineEditDef, CREATE, { t: 'cancel-create-folder' })?.state
    ).toEqual(INLINE_EDIT_IDLE);
    expect(step(inlineEditDef, CREATE, { t: 'cancel-all' })?.state).toEqual(
      INLINE_EDIT_IDLE
    );
  });
});

describe('committing', () => {
  it('commits only an open field, asking for the write it names', () => {
    expect(step(inlineEditDef, INLINE_EDIT_IDLE, COMMIT)).toBeUndefined();
    expect(step(inlineEditDef, RENAME, COMMIT)).toEqual({
      state: committing(RENAME),
      commands: [{ t: 'write', id: 7 }],
    });
  });

  it('holds every other change while a write is in flight', () => {
    const events: InlineEditEvent[] = [
      startRename,
      startCreate,
      { t: 'cancel-rename' },
      { t: 'cancel-create-folder' },
      { t: 'cancel-all' },
      COMMIT,
    ];
    for (const event of events) {
      expect(step(inlineEditDef, committing(CREATE), event)).toBeUndefined();
    }
  });

  it('closes the field once its name is saved', () => {
    expect(
      step(inlineEditDef, committing(RENAME), settled(true))?.state
    ).toEqual(INLINE_EDIT_IDLE);
  });

  it('hands a failed write back to its field, for another try', () => {
    expect(
      step(inlineEditDef, committing(CREATE), settled(false))?.state
    ).toEqual(CREATE);
  });

  it('closes a failed field once Drive moved elsewhere while it ran', () => {
    expect(
      step(inlineEditDef, committing(CREATE), settled(false, true))?.state
    ).toEqual(INLINE_EDIT_IDLE);
  });

  it('ignores a write ending with no write in flight', () => {
    expect(step(inlineEditDef, RENAME, settled(false))).toBeUndefined();
    expect(
      step(inlineEditDef, INLINE_EDIT_IDLE, settled(true))
    ).toBeUndefined();
  });
});

describe('sequences', () => {
  it('fails, retries and saves a new folder', () => {
    const run = simulate(inlineEditDef, INLINE_EDIT_IDLE, [
      startCreate,
      COMMIT,
      { t: 'cancel-all' },
      settled(false),
      COMMIT,
      settled(true),
    ]);
    expect(run.state).toEqual(INLINE_EDIT_IDLE);
    expect(run.steps.map((s) => s.result === 'ignored')).toEqual([
      false,
      false,
      true,
      false,
      false,
      false,
    ]);
  });
});

describe('openInlineField', () => {
  it('reads the field through its write', () => {
    expect(openInlineField(INLINE_EDIT_IDLE)).toBeUndefined();
    expect(openInlineField(RENAME)).toBe(RENAME);
    expect(openInlineField(committing(CREATE))).toBe(CREATE);
  });
});
