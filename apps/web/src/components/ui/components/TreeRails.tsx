import { Index, type JSX, Show } from 'solid-js';
import { cn } from '../utils/classname';

type RailPieceProps = {
  /** Places the piece inside the nearest positioned ancestor. */
  class?: string;
  style?: JSX.CSSProperties;
};

/**
 * A straight vertical piece of a thread line.
 *
 * @do Give the positioned ancestor `isolate`: the piece sits behind the
 *   content of that ancestor's stacking context.
 */
export function RailLine(props: RailPieceProps) {
  return (
    <div
      class={cn(
        'pointer-events-none absolute -z-1 channel-rail-left border-thread-rail',
        props.class
      )}
      style={props.style}
    />
  );
}

/**
 * The piece of a thread line that comes down a rail and curves right, into
 * a row. Its box sets how far down and how far right the curve goes.
 */
export function RailElbow(props: RailPieceProps) {
  return (
    <div
      class={cn(
        'pointer-events-none absolute -z-1 channel-rail-left channel-rail-bottom border-thread-rail rounded-bl-[14px]',
        props.class
      )}
      style={props.style}
    />
  );
}

/**
 * Where a tree row's rails sit: CSS lengths from the left and the top of
 * the row's positioned ancestor.
 */
export type TreeRailGeometry = {
  /** The left edge of the outermost rail. */
  left: string;
  /** From one level's rail to the next level's rail. */
  step: string;
  /** How far the elbow reaches right of the parent's rail. */
  elbowWidth: string;
  /** From the row's top to the point where the elbow meets the row. */
  elbowHeight: string;
  /** From the row's top to the start of the rail to its own children. */
  startTop: string;
};

export type TreeRailsProps = {
  /**
   * One entry per row this row is nested under, outermost first: whether
   * that row's rail runs on below this row. The last entry is the parent's
   * rail, which also curves into this row.
   */
  ancestorRails: readonly boolean[];
  /** A rail starts under this row, to the children that follow it. */
  startsRail?: boolean;
  geometry: TreeRailGeometry;
};

/**
 * The thread lines of one row of a tree list: a rail for each ancestor that
 * has a later child, an elbow from the parent's rail into the row, and the
 * start of the row's own rail. Rows that touch draw unbroken lines.
 *
 * @do Render it in a positioned ancestor that spans the row's full height.
 * @dont Draw a rail from a row whose children are hidden.
 */
export function TreeRails(props: TreeRailsProps) {
  const depth = () => props.ancestorRails.length;
  const railLeft = (level: number) =>
    `calc(${props.geometry.left} + ${level} * ${props.geometry.step})`;

  return (
    <>
      <Index each={props.ancestorRails}>
        {(runsOn, level) => (
          <Show when={runsOn()}>
            <RailLine class="inset-y-0" style={{ left: railLeft(level) }} />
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
          }}
        />
      </Show>
      <Show when={props.startsRail}>
        <RailLine
          class="bottom-0"
          style={{ left: railLeft(depth()), top: props.geometry.startTop }}
        />
      </Show>
    </>
  );
}
