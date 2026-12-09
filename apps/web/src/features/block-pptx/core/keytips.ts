/**
 * KeyTips: the letters PowerPoint shows on the ribbon after Alt (or F10),
 * typed to open a tab and run its commands without the mouse. Tabs and the
 * common commands keep PowerPoint's letters; the rest are given letters from
 * their names, never one that starts another (so typing always resolves).
 */

import type { MachineDef, Transition } from '@macro-inc/machine';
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

/**
 * Where KeyTips are: off, on the tabs, a tab's commands, or an open menu
 * (`depth` counts submenus, so each opens as a new state and is measured).
 */
export type KeyTipState =
  | { t: 'off' }
  | { t: 'tabs' }
  | { t: 'commands' }
  | { t: 'menu'; depth: number };

export type KeyTipLevel = Exclude<KeyTipState['t'], 'off'>;

export type KeyTipEvent =
  /** Alt tapped, or F10: on from off, off from on. */
  | { t: 'toggle' }
  /** A KeyTip ran and opened the next level. */
  | { t: 'opened'; level: 'commands' | 'menu' }
  /** Escape: up a level (off from the tabs). */
  | { t: 'back' }
  | { t: 'close' };

type Step = Transition<KeyTipState, never> | undefined;
const OFF: Step = { state: { t: 'off' } };

/** Where `opened` leads from a level; a menu inside a menu goes one deeper. */
function open(level: 'commands' | 'menu', depth: number): Step {
  return {
    state: level === 'menu' ? { t: 'menu', depth } : { t: 'commands' },
  };
}

export const keyTipsDef: MachineDef<KeyTipState, KeyTipEvent> = {
  off: {
    on: (_, e) =>
      match(e)
        .with({ t: 'toggle' }, (): Step => ({ state: { t: 'tabs' } }))
        .with({ t: 'opened' }, { t: 'back' }, { t: 'close' }, () => undefined)
        .exhaustive(),
  },
  tabs: {
    on: (_, e) =>
      match(e)
        .with({ t: 'opened' }, ({ level }) => open(level, 0))
        .with({ t: 'toggle' }, { t: 'back' }, { t: 'close' }, () => OFF)
        .exhaustive(),
  },
  commands: {
    on: (_, e) =>
      match(e)
        .with({ t: 'opened' }, ({ level }) => open(level, 0))
        .with({ t: 'back' }, (): Step => ({ state: { t: 'tabs' } }))
        .with({ t: 'toggle' }, { t: 'close' }, () => OFF)
        .exhaustive(),
  },
  menu: {
    on: (s, e) =>
      match(e)
        .with({ t: 'opened' }, ({ level }) => open(level, s.depth + 1))
        .with({ t: 'back' }, (): Step => ({ state: { t: 'commands' } }))
        .with({ t: 'toggle' }, { t: 'close' }, () => OFF)
        .exhaustive(),
  },
};
