import type { TreeRowRails } from '@app/util/tree';
import { RailElbow, RailLine, type TreeRailGeometry } from '@ui';
import { createContext, Index, type JSX, Show, useContext } from 'solid-js';

/**
 * The tree's thread lines as controls: a click on a branch's line opens or
 * closes that branch, and the pointer on it lights the whole branch in the
 * accent color. The task list provides it.
 */
export type TaskTreeLines = {
  /** The task whose branch the pointer is on. */
  hovered: () => string | undefined;
  setHovered: (taskId: string | undefined) => void;
  toggle: (taskId: string) => void;
};

export const TaskTreeLinesContext = createContext<TaskTreeLines>();

/** Half the width of a line's hit area, either side of the line. */
const HIT_HALF_WIDTH = '0.375rem';

/**
 * A transparent box over one piece of a thread line that takes the pointer
 * for the branch that owns the piece. The rails' box is hidden from
 * assistive technology: the keyboard opens and closes branches with Left
 * and Right.
 */
function LineHitArea(props: {
  owner: string;
  lines: TaskTreeLines;
  style: JSX.CSSProperties;
  /** Marks the hit area of a collapsed branch's mark, not of a line. */
  mark?: boolean;
}) {
  const stop = (event: Event) => event.stopPropagation();
  return (
    <div
      class="pointer-events-auto absolute"
      style={{ width: `calc(2 * ${HIT_HALF_WIDTH})`, ...props.style }}
      data-task-tree-line={props.mark ? undefined : props.owner}
      data-task-tree-mark={props.mark ? props.owner : undefined}
      onPointerEnter={() => props.lines.setHovered(props.owner)}
      onPointerLeave={() => {
        if (props.lines.hovered() === props.owner)
          props.lines.setHovered(undefined);
      }}
      // Neither the row's drag nor its click (which opens the task) starts.
      onPointerDown={stop}
      onMouseDown={stop}
      onClick={(event) => {
        event.stopPropagation();
        props.lines.toggle(props.owner);
      }}
    />
  );
}

/**
 * One row's thread lines, each piece owned by the branch it belongs to: a
 * rail that runs on belongs to that ancestor, the elbow into the row to the
 * parent, and the rail that starts under the row to the row itself. A row
 * whose subtasks are hidden shows the Stub mark (`CollapsedMark`) instead of
 * its rail, which opens it.
 */
export function TaskTreeLineRails(props: {
  rails: TreeRowRails;
  geometry: TreeRailGeometry;
  /**
   * The row's ancestors' task ids, outermost first. A ghost row has none,
   * and its pieces take no pointer.
   */
  ancestorIds?: readonly string[];
  taskId: string;
  /** The row has subtasks and hides them. */
  collapsed: boolean;
}) {
  const lines = useContext(TaskTreeLinesContext);
  const depth = () => props.rails.ancestorRails.length;
  const railLeft = (level: number) =>
    `calc(${props.geometry.left} + ${level} * ${props.geometry.step})`;
  const hitLeft = (level: number) =>
    `calc(${railLeft(level)} + var(--channel-rail-width) / 2 - ${HIT_HALF_WIDTH})`;
  const ownerAt = (level: number) => props.ancestorIds?.[level];
  const litStyle = (owner: string | undefined): JSX.CSSProperties =>
    owner !== undefined && lines?.hovered() === owner
      ? { 'border-color': 'var(--color-accent)' }
      : {};

  const hit = (
    owner: string | undefined,
    style: JSX.CSSProperties,
    mark?: boolean
  ) => (
    <Show when={props.ancestorIds && lines && owner}>
      {(id) => (
        <LineHitArea owner={id()} lines={lines!} style={style} mark={mark} />
      )}
    </Show>
  );

  return (
    <>
      <Index each={props.rails.ancestorRails}>
        {(runsOn, level) => (
          <Show when={runsOn()}>
            <RailLine
              class="inset-y-0"
              style={{ left: railLeft(level), ...litStyle(ownerAt(level)) }}
            />
            {hit(ownerAt(level), { left: hitLeft(level), top: 0, bottom: 0 })}
          </Show>
        )}
      </Index>
      <Show when={depth() > 0}>
        <RailElbow
          class="top-0"
          style={{
            left: railLeft(depth() - 1),
            width: props.geometry.elbowWidth,
            height: props.geometry.elbowHeight,
            ...litStyle(ownerAt(depth() - 1)),
          }}
        />
        {hit(ownerAt(depth() - 1), {
          left: hitLeft(depth() - 1),
          top: 0,
          height: props.geometry.elbowHeight,
        })}
      </Show>
      <Show when={props.rails.startsRail}>
        <RailLine
          class="bottom-0"
          style={{
            left: railLeft(depth()),
            top: props.geometry.startTop,
            ...litStyle(props.taskId),
          }}
        />
        {hit(props.taskId, {
          left: hitLeft(depth()),
          top: props.geometry.startTop,
          bottom: 0,
        })}
      </Show>
      <Show when={props.collapsed}>
        <CollapsedMark
          left={railLeft(depth())}
          top={props.geometry.startTop}
          elbowWidth={props.geometry.elbowWidth}
          style={litStyle(props.taskId)}
        />
        {hit(
          props.taskId,
          {
            left: hitLeft(depth()),
            top: 'calc(var(--task-row-height) * 0.55)',
            bottom: `calc(-1 * ${MARK_RUN})`,
          },
          true
        )}
      </Show>
    </>
  );
}

/**
 * How far the mark's thread runs on below the row: half a row, taken from the
 * row height variable (`--task-row-height`, task-list.css).
 */
const MARK_RUN = 'calc(var(--task-row-height) * 0.5)';
/** A tick's height: the vertical a short elbow comes down before it curves. */
const TICK_HEIGHT = '0.5rem';

/**
 * The Stub mark under a row whose subtasks are hidden: the row's rail runs on
 * a short way below the row and fades over its last quarter, with two short
 * elbow ticks along it, like the elbows into hidden subtasks. It is drawn
 * with the pieces and the numbers of the real thread lines (the row's rail
 * left and `startTop`, the rail's width and color), so its rail sits exactly
 * where the real one does once the branch opens. It overhangs the row
 * without adding height.
 *
 * `left` stays a prop read in the styles: a drop that changes the row's depth
 * keeps this component, and the mark must follow the new depth.
 */
function CollapsedMark(props: {
  left: string;
  top: string;
  elbowWidth: string;
  /** The accent color while the branch is lit. */
  style: JSX.CSSProperties;
}) {
  const tick = (bottom: string) => (
    <RailElbow
      style={{
        left: props.left,
        width: props.elbowWidth,
        height: TICK_HEIGHT,
        bottom,
        ...props.style,
      }}
    />
  );
  return (
    <>
      <RailLine
        class="[mask-image:linear-gradient(to_bottom,black_75%,transparent)]"
        style={{
          left: props.left,
          top: props.top,
          bottom: `calc(-1 * ${MARK_RUN})`,
          ...props.style,
        }}
      />
      {tick(`calc(-0.4 * ${MARK_RUN})`)}
      {tick(`calc(-1 * ${MARK_RUN})`)}
    </>
  );
}
