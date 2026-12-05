/**
 * KeyTips: the letters PowerPoint shows on the ribbon after Alt (or F10),
 * typed to open a tab and run its commands without the mouse. Tabs and the
 * common commands keep PowerPoint's letters; the rest are given letters from
 * their names, never one that starts another (so typing always resolves).
 */

import { match } from 'ts-pattern';

/** PowerPoint's tab KeyTips. */
export const TAB_KEYTIPS: Readonly<Record<string, string>> = {
  home: 'H',
  insert: 'N',
  design: 'G',
  transitions: 'K',
  animations: 'A',
  slideshow: 'S',
  review: 'R',
  view: 'W',
  'slide-master': 'M',
  'shape-format': 'JD',
  'picture-format': 'JP',
  'table-design': 'JT',
  'table-layout': 'JL',
  'chart-design': 'JC',
  'smartart-design': 'JS',
  equation: 'JE',
};

/** PowerPoint's KeyTips for common commands, by name (any case). */
const COMMAND_KEYTIPS: Readonly<Record<string, string>> = {
  paste: 'V',
  cut: 'X',
  copy: 'C',
  'format painter': 'FP',
  'new slide': 'I',
  layout: 'L',
  section: 'T',
  font: 'FF',
  'font size': 'FS',
  'increase font size': 'FG',
  'decrease font size': 'FK',
  'clear formatting': 'E',
  bold: '1',
  italic: '2',
  underline: '3',
  strikethrough: '4',
  'character spacing': '6',
  'change case': '7',
  'font color': 'FC',
  bullets: 'U',
  numbering: 'N',
  'decrease list level': 'AO',
  'increase list level': 'AI',
  'line spacing': 'K',
  'align left': 'AL',
  center: 'AC',
  'align right': 'AR',
  justify: 'AJ',
  'text direction': 'AT',
  'align text': 'AV',
  shapes: 'SH',
  arrange: 'G',
  'shape fill': 'SF',
  'shape outline': 'SO',
  'shape effects': 'SE',
  find: 'FD',
  replace: 'R',
  table: 'T',
  pictures: 'P',
  'text box': 'X',
  chart: 'C',
  smartart: 'M',
  wordart: 'W',
  link: 'IL',
  'header & footer': 'H',
  equation: 'E',
  symbol: 'U',
};

/** PowerPoint's KeyTip for a command, if it has one. */
export function preferredKeyTip(label: string): string | undefined {
  return COMMAND_KEYTIPS[label.trim().toLowerCase()];
}

/** Letters and digits of a name, upper case. */
function keysOf(label: string): string[] {
  return [...label.toUpperCase()].filter((c) => /[A-Z0-9]/.test(c));
}

/** The first letter of each word of a name, upper case. */
function initialsOf(label: string): string[] {
  return label
    .split(/[\s&/-]+/)
    .map((word) => keysOf(word)[0])
    .filter((c): c is string => c !== undefined);
}

/**
 * KeyTips for controls named `labels`, in order. `preferred` gives a
 * control's own KeyTip (a tab's, or PowerPoint's for a common command),
 * kept when it does not clash. The rest take their first letter when no
 * other control wants it, else two letters from their name. No KeyTip is
 * the start of another, so each typed sequence picks one control.
 */
export function assignKeyTips(
  labels: readonly string[],
  preferred: (label: string, index: number) => string | undefined = (label) =>
    preferredKeyTip(label)
): string[] {
  const tips: (string | undefined)[] = labels.map(() => undefined);
  const taken: string[] = [];
  const free = (tip: string) =>
    !taken.some((t) => t.startsWith(tip) || tip.startsWith(t));
  const take = (index: number, tip: string) => {
    tips[index] = tip;
    taken.push(tip);
  };

  labels.forEach((label, i) => {
    const tip = preferred(label, i);
    if (tip && free(tip)) take(i, tip);
  });

  const open = () => labels.flatMap((_, i) => (tips[i] ? [] : [i]));
  const first = (i: number) => keysOf(labels[i])[0] ?? 'Z';
  for (const i of open()) {
    const letter = first(i);
    const wanted = open().filter((j) => first(j) === letter).length;
    if (wanted === 1 && free(letter)) take(i, letter);
  }

  for (const i of open()) {
    const letter = first(i);
    const seconds = [
      ...initialsOf(labels[i]).slice(1),
      ...keysOf(labels[i]).slice(1),
      ...'ABCDEFGHIJKLMNOPQRSTUVWXYZ123456789',
    ];
    const lead = [letter, ...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'].find((l) =>
      seconds.some((s) => free(l + s))
    );
    const second = lead && seconds.find((s) => free(lead + s));
    if (lead && second) take(i, lead + second);
  }
  return tips.map((tip) => tip ?? '');
}

/** What a typed sequence picks: one KeyTip, a start shared by several, or none. */
export type KeyTipMatch =
  | { kind: 'exact'; index: number }
  | { kind: 'partial' }
  | { kind: 'none' };

export function matchKeyTip(
  tips: readonly string[],
  typed: string
): KeyTipMatch {
  const exact = tips.indexOf(typed);
  if (exact >= 0) return { kind: 'exact', index: exact };
  return tips.some((tip) => tip.startsWith(typed))
    ? { kind: 'partial' }
    : { kind: 'none' };
}

/** Where KeyTips are: off, on the tabs, a tab's commands, or an open menu. */
export type KeyTipLevel = 'tabs' | 'commands' | 'menu';
export type KeyTipState =
  | { t: 'off' }
  | {
      t: KeyTipLevel /** Letters typed toward a two-letter KeyTip. */;
      typed: string;
    };

export type KeyTipEvent =
  /** Alt tapped, or F10: on from off, off from on. */
  | { t: 'toggle' }
  /** A letter that starts a KeyTip (the view checks it against the badges). */
  | { t: 'type'; key: string }
  | { t: 'backspace' }
  /** Escape: clears what was typed, else goes up a level (off from the tabs). */
  | { t: 'back' }
  /** A KeyTip ran and opened the next level. */
  | { t: 'opened'; level: KeyTipLevel }
  | { t: 'close' };

const OFF: KeyTipState = { t: 'off' };
const PARENT: Record<KeyTipLevel, KeyTipLevel | 'off'> = {
  tabs: 'off',
  commands: 'tabs',
  menu: 'commands',
};

/** Applies `change` to a level's state; off stays off. */
function whileOn(
  state: KeyTipState,
  change: (on: Exclude<KeyTipState, { t: 'off' }>) => KeyTipState
): KeyTipState {
  return state.t === 'off' ? state : change(state);
}

export function nextKeyTipState(
  state: KeyTipState,
  event: KeyTipEvent
): KeyTipState {
  return match(event)
    .with(
      { t: 'toggle' },
      (): KeyTipState => (state.t === 'off' ? { t: 'tabs', typed: '' } : OFF)
    )
    .with({ t: 'close' }, () => OFF)
    .with({ t: 'opened' }, ({ level }) => ({ t: level, typed: '' }))
    .with({ t: 'type' }, ({ key }) =>
      whileOn(state, (on) => ({ ...on, typed: on.typed + key.toUpperCase() }))
    )
    .with({ t: 'backspace' }, () =>
      whileOn(state, (on) => ({ ...on, typed: on.typed.slice(0, -1) }))
    )
    .with({ t: 'back' }, () =>
      whileOn(state, (on): KeyTipState => {
        if (on.typed) return { ...on, typed: '' };
        const parent = PARENT[on.t];
        return parent === 'off' ? OFF : { t: parent, typed: '' };
      })
    )
    .exhaustive();
}
