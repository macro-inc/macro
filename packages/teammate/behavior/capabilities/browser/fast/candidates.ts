/**
 * What the fast loop may do on a page: its visible controls, read from one
 * AI snapshot with boxes, and the operations they allow. Each control keeps
 * the ref the snapshot gave it, so whatever is chosen is executed on the
 * node that was observed; model output only ever picks among these.
 */

/** Every operation the decision model may pick. */
export const operations = [
  'CLICK',
  'TYPE_TEXT',
  'SELECT',
  'PRESS',
  'SCROLL_UP',
  'SCROLL_DOWN',
  'WAIT',
  'DONE',
  'BLOCKED',
] as const;

export type Operation = (typeof operations)[number];

/** Operations that act on an element. */
export type Targeted = Extract<
  Operation,
  'CLICK' | 'TYPE_TEXT' | 'SELECT' | 'PRESS'
>;

export const targeted = [
  'CLICK',
  'TYPE_TEXT',
  'SELECT',
  'PRESS',
] as const satisfies readonly Targeted[];

/**
 * The keys PRESS may press, in a field: Enter submits a form with no button
 * (a search box), ArrowDown and ArrowUp move through suggestions, Escape
 * closes them, Tab moves on. Named keys only, never a printable one, so a
 * press can't type a password or a code.
 */
export const keys = ['Enter', 'Tab', 'Escape', 'ArrowDown', 'ArrowUp'] as const;

export type Key = (typeof keys)[number];

/** Operations the browser executes; DONE and BLOCKED end the loop instead. */
export const executed = [
  'CLICK',
  'TYPE_TEXT',
  'SELECT',
  'PRESS',
  'SCROLL_UP',
  'SCROLL_DOWN',
  'WAIT',
] as const satisfies readonly Operation[];

export type Executed = (typeof executed)[number];

/** Whether an operation acts on an element. */
export const isTargeted = (operation: Operation): operation is Targeted =>
  targeted.some((each) => each === operation);

/** A box in viewport CSS pixels. */
export type Box = {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
};

/** One element of the snapshot, as parsed. */
export type SnapshotNode = {
  readonly role: string;
  readonly name: string;
  readonly ref?: string;
  /** The text after the colon: a field's value, a heading's text. */
  readonly value: string;
  readonly states: readonly string[];
  readonly box?: Box;
  readonly depth: number;
  /** The `[ref=…]` of the element it sits in, for a native select's options. */
  readonly parentRef?: string;
};

/** A control the loop may act on, by its ref. */
export type Control = {
  readonly ref: string;
  readonly role: string;
  readonly name: string;
  readonly value: string;
  readonly states: readonly string[];
  readonly operations: readonly Targeted[];
  /** A native select's options, by label. */
  readonly options: readonly string[];
};

/** A target of one operation's head: a control, and for SELECT one option. */
export type Target = {
  readonly key: string;
  readonly ref: string;
  readonly option?: string;
};

const line =
  /^(?<indent>\s*)- (?<role>[a-zA-Z/]+)(?: "(?<name>(?:[^"\\]|\\.)*)")?(?<attributes>(?: \[[^\]]*\])*)(?::(?: (?<value>.*))?)?$/;
const attribute = /\[([^\]=]+)(?:=([^\]]*))?\]/g;

const unescaped = (text: string): string => text.replace(/\\(.)/g, '$1');

/** The snapshot's elements, in order, with their refs, states and boxes. */
export const parseSnapshot = (snapshot: string): readonly SnapshotNode[] => {
  const nodes: SnapshotNode[] = [];
  // The ref of the nearest ancestor at each depth.
  const refs: (string | undefined)[] = [];
  for (const text of snapshot.split('\n')) {
    const match = line.exec(text);
    if (match?.groups === undefined) continue;
    const {
      indent = '',
      role = '',
      name,
      attributes = '',
      value,
    } = match.groups;
    if (role.startsWith('/')) continue;
    const depth = indent.length / 2;
    let ref: string | undefined;
    let box: Box | undefined;
    const states: string[] = [];
    for (const [, key = '', given] of attributes.matchAll(attribute)) {
      if (key === 'ref') ref = given;
      else if (key === 'box') {
        const [x = 0, y = 0, width = 0, height = 0] = (given ?? '')
          .split(',')
          .map(Number);
        box = { x, y, width, height };
      } else if (key !== 'cursor')
        states.push(given === undefined ? key : `${key}=${given}`);
      else states.push('pointer');
    }
    const parentRef = refs
      .slice(0, depth)
      .findLast((each) => each !== undefined);
    refs.length = depth;
    refs[depth] = ref;
    nodes.push({
      role,
      name: name === undefined ? '' : unescaped(name),
      value: value === undefined ? '' : unescaped(value.replace(/^"|"$/g, '')),
      states,
      depth,
      ...(ref === undefined ? {} : { ref }),
      ...(box === undefined ? {} : { box }),
      ...(parentRef === undefined ? {} : { parentRef }),
    });
  }
  return nodes;
};

const clickable = new Set([
  'button',
  'link',
  'checkbox',
  'radio',
  'switch',
  'tab',
  'menuitem',
  'menuitemcheckbox',
  'menuitemradio',
  'option',
  'treeitem',
  'combobox',
  'gridcell',
  'row',
  'cell',
  'listitem',
  'img',
  'generic',
  'summary',
]);
const pointerOnly = new Set([
  'gridcell',
  'row',
  'cell',
  'listitem',
  'img',
  'generic',
]);
const editable = new Set(['textbox', 'searchbox', 'combobox', 'spinbutton']);

const toggles = new Set([
  'checkbox',
  'radio',
  'switch',
  'menuitemcheckbox',
  'menuitemradio',
]);

/**
 * A control's states as the decision model reads them. The snapshot marks a
 * checked box and leaves an unchecked one bare, so a bare one says so: the
 * model can't otherwise tell a box still to tick from one it can't see.
 */
const shownStates = (node: SnapshotNode): readonly string[] => {
  const states = node.states.filter((state) => state !== 'pointer');
  return toggles.has(node.role) &&
    !states.some((state) => state.startsWith('checked'))
    ? [...states, 'unchecked']
    : states;
};

/** The viewport, to keep only what a person would see. */
export type Viewport = { readonly width: number; readonly height: number };

/** Whether a box shows at least partly inside the viewport. */
export const inView = (box: Box | undefined, viewport: Viewport): boolean =>
  box !== undefined &&
  box.width > 0 &&
  box.height > 0 &&
  box.x < viewport.width &&
  box.y < viewport.height &&
  box.x + box.width > 0 &&
  box.y + box.height > 0;

/**
 * The visible, enabled controls, each with the operations it allows. A
 * native select (a combobox whose options are in the snapshot) is SELECT,
 * not TYPE_TEXT or PRESS; an element shown only by its pointer cursor needs a name.
 */
export const controlsOf = (
  nodes: readonly SnapshotNode[],
  viewport: Viewport
): readonly Control[] => {
  const optionsOf = new Map<string, string[]>();
  for (const node of nodes)
    if (node.role === 'option' && node.parentRef !== undefined) {
      const list = optionsOf.get(node.parentRef) ?? [];
      list.push(node.name);
      optionsOf.set(node.parentRef, list);
    }
  const controls: Control[] = [];
  for (const node of nodes) {
    const { ref } = node;
    if (ref === undefined || !inView(node.box, viewport)) continue;
    if (node.states.includes('disabled')) continue;
    const options = optionsOf.get(ref) ?? [];
    const native = node.role === 'combobox' && options.length > 0;
    const allowed: Targeted[] = [];
    if (native) allowed.push('SELECT');
    else {
      const pointer = node.states.includes('pointer');
      if (
        clickable.has(node.role) &&
        (!pointerOnly.has(node.role) || (pointer && node.name !== ''))
      )
        allowed.push('CLICK');
      // A key is pressed in a field: where Enter submits and arrows pick.
      if (editable.has(node.role)) allowed.push('TYPE_TEXT', 'PRESS');
    }
    // An option of a native select is chosen through SELECT on the select.
    if (node.role === 'option' && node.parentRef !== undefined) {
      const parent = nodes.find((each) => each.ref === node.parentRef);
      if (parent?.role === 'combobox') continue;
    }
    if (allowed.length === 0) continue;
    controls.push({
      ref,
      role: node.role,
      name: node.name,
      value: native
        ? (nodes.find(
            (each) => each.parentRef === ref && each.states.includes('selected')
          )?.name ?? '')
        : node.value,
      states: shownStates(node),
      operations: allowed,
      options,
    });
  }
  return controls;
};

/** The most targets each operation's head offers, so a decision stays within a few parallel requests. */
export const mostTargets: Readonly<Record<Targeted, number>> = {
  CLICK: 48,
  TYPE_TEXT: 16,
  SELECT: 24,
  PRESS: 16,
};

/** Each targeted operation's candidates, in page order, capped. */
export const headsOf = (
  controls: readonly Control[]
): Readonly<Record<Targeted, readonly Target[]>> => {
  const heads: Record<Targeted, Target[]> = {
    CLICK: [],
    TYPE_TEXT: [],
    SELECT: [],
    PRESS: [],
  };
  for (const control of controls)
    for (const operation of control.operations) {
      const head = heads[operation];
      if (operation === 'SELECT')
        for (const option of control.options) {
          if (head.length >= mostTargets.SELECT) break;
          head.push({
            key: `${control.ref}:${head.length}`,
            ref: control.ref,
            option,
          });
        }
      else if (head.length < mostTargets[operation])
        head.push({ key: control.ref, ref: control.ref });
    }
  return heads;
};

/** How a control reads to the decision model: one short line. */
export const describe = (control: Control): string => {
  const states =
    control.states.length === 0 ? '' : ` [${control.states.join(', ')}]`;
  const value =
    control.value === '' ? '' : ` = ${JSON.stringify(control.value)}`;
  return `${control.role} ${JSON.stringify(control.name)}${value}${states}`.slice(
    0,
    200
  );
};
