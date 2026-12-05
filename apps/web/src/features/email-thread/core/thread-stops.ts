import {
  isTruncatedMiddleMessage,
  type NavDirection,
  truncatedMiddleCount,
} from './thread-window';

export type ThreadStop =
  | { kind: 'title' }
  | { kind: 'message'; index: number }
  | { kind: 'hidden-chip' }
  | { kind: 'composer' };

export type HoveredThreadStop =
  | { kind: 'message'; id: string }
  | { kind: 'hidden-chip' };

function sameStop(left: ThreadStop, right: ThreadStop): boolean {
  if (left.kind !== right.kind) return false;
  if (left.kind === 'message' && right.kind === 'message') {
    return left.index === right.index;
  }
  return true;
}

/** Visible reading order: title, shown cards, optional chip, optional composer. */
export function shownStops(args: {
  length: number;
  /** Messages the thread opened with; defaults to all of them. */
  openedLength?: number;
  showMiddle: boolean;
  /** The card an open reply sits in; its composer stop follows that card. */
  composerAfter?: number;
}): ThreadStop[] {
  const stops: ThreadStop[] = [{ kind: 'title' }];
  const openedLength = args.openedLength ?? args.length;
  const hideMiddle = !args.showMiddle && truncatedMiddleCount(openedLength) > 0;
  for (let i = 0; i < args.length; i++) {
    if (hideMiddle && isTruncatedMiddleMessage(i, openedLength)) continue;
    stops.push({ kind: 'message', index: i });
    if (hideMiddle && i === 0) stops.push({ kind: 'hidden-chip' });
    if (i === args.composerAfter) stops.push({ kind: 'composer' });
  }
  return stops;
}

export function adjacentStop(
  stops: ThreadStop[],
  current: ThreadStop,
  dir: NavDirection
): ThreadStop | undefined {
  const index = stops.findIndex((stop) => sameStop(stop, current));
  if (index < 0) return undefined;
  return dir === 'next' ? stops[index + 1] : stops[index - 1];
}

/** Only the arrow keys stop in an open reply: a letter key would then type
 * into it instead of moving on. */
export function stepOverComposer(
  stops: ThreadStop[],
  stop: ThreadStop | undefined,
  dir: NavDirection,
  key: string | undefined
): ThreadStop | undefined {
  if (stop?.kind !== 'composer' || key === 'ArrowDown' || key === 'ArrowUp')
    return stop;
  return adjacentStop(stops, stop, dir);
}

/** First Arrow with no cursor: next lands on the oldest card, prev on the newest. */
function enterListStop(
  stops: ThreadStop[],
  dir: NavDirection
): ThreadStop | undefined {
  const messages = stops.filter((stop) => stop.kind === 'message');
  return dir === 'prev' ? messages.at(-1) : messages[0];
}

export function threadStopFromHover(
  hover: HoveredThreadStop | undefined,
  messageIds: Array<string | undefined>
): ThreadStop | undefined {
  if (!hover) return undefined;
  if (hover.kind === 'hidden-chip') return { kind: 'hidden-chip' };
  const index = messageIds.indexOf(hover.id);
  if (index < 0) return undefined;
  return { kind: 'message', index };
}

/** Keyboard cursor wins. Otherwise the first arrow steps off the hovered stop. */
export function nextThreadStop(args: {
  stops: ThreadStop[];
  keyboard: ThreadStop | undefined;
  hover: ThreadStop | undefined;
  dir: NavDirection;
}): ThreadStop | undefined {
  const from = args.keyboard ?? args.hover;
  if (from) return adjacentStop(args.stops, from, args.dir);
  return enterListStop(args.stops, args.dir);
}
