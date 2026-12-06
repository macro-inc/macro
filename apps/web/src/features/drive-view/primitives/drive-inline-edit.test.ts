import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { createDriveInlineEdit } from './drive-inline-edit';

const RENAME = {
  id: 'doc-1',
  name: 'Plan',
  isFolder: false,
  surface: 'list',
} as const;

function setup() {
  return createRoot((dispose) => {
    const [visit, setVisit] = createSignal({});
    const edit = createDriveInlineEdit({ visit });
    return { edit, dispose, moveAway: () => setVisit({}) };
  });
}

/** A write the test settles by hand. */
function heldWrite() {
  const held = Promise.withResolvers<boolean>();
  let calls = 0;
  return {
    operation: () => {
      calls += 1;
      return held.promise;
    },
    calls: () => calls,
    settle: held.resolve,
    reject: held.reject,
  };
}

describe('createDriveInlineEdit', () => {
  it('closes the field when the write saves', async () => {
    const { edit, dispose } = setup();
    edit.startRename(RENAME);
    const write = heldWrite();

    const commit = edit.runCommit(write.operation);
    expect(edit.isPending()).toBe(true);
    write.settle(true);

    expect(await commit).toBe(true);
    expect(edit.isEditing()).toBe(false);
    dispose();
  });

  it('keeps the field open for another try when the write is refused or rejects', async () => {
    const { edit, dispose } = setup();
    edit.startRename(RENAME);

    expect(await edit.runCommit(async () => false)).toBe(false);
    expect(edit.renaming()).toEqual(RENAME);
    expect(edit.isPending()).toBe(false);

    const offline = new Error('offline');
    await expect(edit.runCommit(() => Promise.reject(offline))).rejects.toBe(
      offline
    );
    expect(edit.renaming()).toEqual(RENAME);
    dispose();
  });

  it('writes nothing without an open field or while a write runs', async () => {
    const { edit, dispose } = setup();
    const idle = heldWrite();
    expect(await edit.runCommit(idle.operation)).toBe(false);
    expect(idle.calls()).toBe(0);

    edit.startCreateFolder({ parentId: null, surface: 'sidebar' });
    const first = heldWrite();
    const second = heldWrite();
    const commit = edit.runCommit(first.operation);
    expect(await edit.runCommit(second.operation)).toBe(false);
    expect(second.calls()).toBe(0);

    first.settle(true);
    expect(await commit).toBe(true);
    dispose();
  });

  it('closes the field when Drive moved to another tab while the write ran', async () => {
    const { edit, dispose, moveAway } = setup();
    edit.startRename(RENAME);
    const write = heldWrite();

    const commit = edit.runCommit(write.operation);
    moveAway();
    write.settle(false);

    expect(await commit).toBe(false);
    expect(edit.isEditing()).toBe(false);
    dispose();
  });

  it('answers false at once when Drive closes mid-write, and writes nothing after', async () => {
    const { edit, dispose } = setup();
    edit.startRename(RENAME);
    const write = heldWrite();

    const commit = edit.runCommit(write.operation);
    dispose();

    expect(await commit).toBe(false);
    expect(write.calls()).toBe(1);
    write.settle(true);

    const late = heldWrite();
    expect(await edit.runCommit(late.operation)).toBe(false);
    expect(late.calls()).toBe(0);
  });
});
