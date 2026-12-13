import type { TreeRowRails } from '@app/util/tree';
import { fireEvent, render } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import {
  TaskTreeLineRails,
  type TaskTreeLines,
  TaskTreeLinesContext,
} from './task-tree-lines';

const GEOMETRY = {
  left: '0.5rem',
  step: '1.25rem',
  elbowWidth: '1rem',
  elbowHeight: '1.375rem',
  startTop: '2.25rem',
};

/** One row's lines, inside a provider that records what they toggle. */
function renderRow(props: {
  rails: () => TreeRowRails;
  ancestorIds?: readonly string[];
  collapsed?: boolean;
}) {
  const toggled: string[] = [];
  const [hovered, setHovered] = createSignal<string>();
  const lines: TaskTreeLines = {
    hovered,
    setHovered,
    toggle: (taskId) => toggled.push(taskId),
  };
  const view = render(() => (
    <TaskTreeLinesContext.Provider value={lines}>
      <TaskTreeLineRails
        rails={props.rails()}
        geometry={GEOMETRY}
        ancestorIds={props.ancestorIds}
        taskId="t"
        collapsed={props.collapsed ?? false}
      />
    </TaskTreeLinesContext.Provider>
  ));
  /** Where each drawn piece of a line is. */
  const pieces = () =>
    [
      ...view.container.querySelectorAll<HTMLElement>('.border-thread-rail'),
    ].map((piece) => ({ left: piece.style.left, top: piece.style.top }));
  return { view, toggled, hovered, pieces };
}

describe('TaskTreeLineRails', () => {
  // A row under `a`, then `b`; `a`'s rail runs on below it, and the row's
  // own rail starts under it.
  const NESTED = { ancestorRails: [true, true], startsRail: true };

  it("opens or closes the branch that owns the line, not the row's", () => {
    const row = renderRow({ rails: () => NESTED, ancestorIds: ['a', 'b'] });
    const hit = (owner: string) =>
      row.view.container.querySelectorAll<HTMLElement>(
        `[data-task-tree-line="${owner}"]`
      );

    // `a` owns its running rail; `b` its rail and the elbow into the row.
    expect([hit('a').length, hit('b').length, hit('t').length]).toEqual([
      1, 2, 1,
    ]);
    fireEvent.click(hit('a')[0]);
    fireEvent.click(hit('t')[0]);
    expect(row.toggled).toEqual(['a', 't']);
  });

  it('lights the branch that owns the line under the pointer', () => {
    const row = renderRow({ rails: () => NESTED, ancestorIds: ['a', 'b'] });
    const hit = row.view.container.querySelector<HTMLElement>(
      '[data-task-tree-line="b"]'
    );

    fireEvent.pointerEnter(hit!);
    expect(row.hovered()).toBe('b');

    fireEvent.pointerLeave(hit!);
    expect(row.hovered()).toBeUndefined();
  });

  it('opens a collapsed branch from its Stub mark', () => {
    const row = renderRow({
      rails: () => ({ ancestorRails: [], startsRail: false }),
      ancestorIds: [],
      collapsed: true,
    });

    fireEvent.click(
      row.view.container.querySelector<HTMLElement>(
        '[data-task-tree-mark="t"]'
      )!
    );
    expect(row.toggled).toEqual(['t']);
  });

  it('takes no pointer on a ghost row, which has no ancestor ids', () => {
    const row = renderRow({ rails: () => NESTED, collapsed: true });

    expect(row.pieces()).toHaveLength(4 + 3);
    expect(
      row.view.container.querySelector(
        '[data-task-tree-line], [data-task-tree-mark]'
      )
    ).toBeNull();
  });

  it('draws the Stub mark where the real rail starts under the row', () => {
    const rail = (startsRail: boolean) => {
      const row = renderRow({
        rails: () => ({ ancestorRails: [], startsRail }),
        ancestorIds: [],
        collapsed: !startsRail,
      });
      const [{ left, top }] = row.pieces();
      row.view.unmount();
      return { left, top };
    };

    expect(rail(true).left).toBeTruthy();
    expect(rail(false)).toEqual(rail(true));
  });

  it('moves the Stub mark with the row when a drop changes its depth', () => {
    const [ancestorRails, setAncestorRails] = createSignal<boolean[]>([]);
    const row = renderRow({
      rails: () => ({ ancestorRails: ancestorRails(), startsRail: false }),
      ancestorIds: [],
      collapsed: true,
    });
    const before = row.pieces()[0];

    setAncestorRails([false]);

    // The elbow into the row comes first now, on the rail the mark was on;
    // the mark's rail is one level in.
    const [elbow, mark] = row.pieces();
    expect(elbow.left).toBe(before.left);
    expect(mark.left).not.toBe(before.left);
  });
});
