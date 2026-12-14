/**
 * One observation for the fast loop, from one AI snapshot with boxes: the
 * visible controls, the visible text, which fields take a secret, whether a
 * human check shows in the viewport, and a fingerprint to tell whether a step changed
 * anything. Pure: the session reads the page, this reads the snapshot.
 */
import { createHash } from 'node:crypto';
import {
  type Control,
  controlsOf,
  inView,
  parseSnapshot,
  type SnapshotNode,
  type Viewport,
} from './candidates.ts';

export type Observed = {
  readonly url: string;
  readonly title: string;
  readonly viewport: Viewport;
  readonly controls: readonly Control[];
  /** The visible text, headings and labels, cut at `mostText`. */
  readonly text: string;
  /** Refs of fields that take a password: never typed by the loop. */
  readonly secrets: readonly string[];
  /** Refs of fields that take a one-time code, filled from the agent's own mailbox. */
  readonly codes: readonly string[];
  /** Refs of email address fields, filled with the agent's own address. */
  readonly emails: readonly string[];
  /** Whether a CAPTCHA or another human check shows. */
  readonly challenge: boolean;
  /** Changes when the page's URL, controls or values do. */
  readonly fingerprint: string;
};

/** The most visible text an observation keeps. */
export const mostText = 3_000;

const textRoles = new Set([
  'text',
  'paragraph',
  'heading',
  'cell',
  'gridcell',
  'columnheader',
  'rowheader',
  'listitem',
  'alert',
  'status',
  'dialog',
  'label',
  'strong',
  'emphasis',
  'caption',
  'term',
  'definition',
  'blockquote',
]);

const challenge =
  /recaptcha|hcaptcha|turnstile|security challenge|verify you are (a )?human|i'?m not a robot|are you a robot/i;

/**
 * Whether each node shows in the viewport: by its own box, or, for a bare
 * text line with no box, by its nearest boxed ancestor's.
 */
const shownNodes = (
  nodes: readonly SnapshotNode[],
  viewport: Viewport
): readonly boolean[] => {
  // Whether the node last seen at each depth shows: the ancestors of the next one.
  const shownAt: boolean[] = [];
  return nodes.map((node) => {
    const parentShown =
      node.depth === 0 ? true : (shownAt[node.depth - 1] ?? true);
    const shown =
      node.box === undefined ? parentShown : inView(node.box, viewport);
    shownAt.length = node.depth;
    shownAt[node.depth] = shown;
    return shown;
  });
};

/** Visible text in page order: what a text node or a heading says, or its name. */
const visibleText = (
  nodes: readonly SnapshotNode[],
  shown: readonly boolean[]
): string => {
  const parts: string[] = [];
  let length = 0;
  for (const [index, node] of nodes.entries()) {
    if (!textRoles.has(node.role) || shown[index] !== true) continue;
    const said = node.value !== '' ? node.value : node.name;
    if (said === '') continue;
    parts.push(said);
    length += said.length + 1;
    if (length >= mostText) break;
  }
  return parts.join('\n').slice(0, mostText);
};

/** A field named for an email address. */
const emailName = /\be-?mail\b/i;
/** A field named for a one-time code: a verification or confirmation code, not a promo or postal one. */
const codeName =
  /\b(verification|confirmation|security|one[- ]time|login|sign[- ]in|6[- ]digit)\s+code\b|\botp\b|\benter (the )?code\b/i;

/** `given` plus the typing fields whose name says the same. */
const alsoNamed = (
  given: readonly string[],
  controls: readonly Control[],
  name: RegExp
): readonly string[] => [
  ...new Set([
    ...given,
    ...controls
      .filter(
        (control) =>
          control.operations.includes('TYPE_TEXT') && name.test(control.name)
      )
      .map((control) => control.ref),
  ]),
];

/** A field named for a password, a passcode or a PIN: never typed by the loop, and its value never read. */
const passwordName = /\bpass(word|code|phrase)\b|\bpin\b/i;

/** The most of a title an observation keeps. */
const mostTitle = 300;

/**
 * What a field holds, as the models may see it: a password's or a code's
 * value never leaves the session's process, only whether it is filled.
 */
const masked = (control: Control, hidden: ReadonlySet<string>): Control =>
  hidden.has(control.ref)
    ? {
        ...control,
        value: '',
        states: [...control.states, control.value === '' ? 'empty' : 'filled'],
      }
    : control;

const digest = (value: unknown): string =>
  createHash('sha256').update(JSON.stringify(value)).digest('base64url');

/** Reads an observation off a snapshot taken with boxes. */
export const observe = ({
  url,
  title,
  snapshot,
  viewport,
  secrets,
  codes = [],
  emails = [],
  nonEditable = [],
  detached = [],
}: {
  readonly url: string;
  readonly title: string;
  readonly snapshot: string;
  readonly viewport: Viewport;
  readonly secrets: readonly string[];
  readonly codes?: readonly string[];
  readonly emails?: readonly string[];
  /** Refs of controls (e.g. custom ARIA comboboxes) that are not text-editable inputs: TYPE_TEXT is stripped. */
  readonly nonEditable?: readonly string[];
  /** Refs that detached while inspecting attributes: skipped rather than acted on. */
  readonly detached?: readonly string[];
}): Observed => {
  const nodes = parseSnapshot(snapshot);
  const nonEditableSet = new Set(nonEditable);
  const detachedSet = new Set(detached);
  const seen = controlsOf(nodes, viewport).flatMap((control) => {
    if (detachedSet.has(control.ref)) return [];
    if (!nonEditableSet.has(control.ref)) return [control];
    const operations = control.operations.filter((op) => op !== 'TYPE_TEXT');
    return operations.length === 0 ? [] : [{ ...control, operations }];
  });
  const passwords = alsoNamed(secrets, seen, passwordName);
  const codeFields = alsoNamed(codes, seen, codeName).filter(
    (ref) => !passwords.includes(ref)
  );
  const hidden = new Set([...passwords, ...codeFields]);
  const controls = seen.map((control) => masked(control, hidden));
  const shown = shownNodes(nodes, viewport);
  const text = visibleText(nodes, shown);
  return {
    url,
    title: title.slice(0, mostTitle),
    viewport,
    controls,
    text,
    secrets: passwords,
    codes: codeFields,
    emails: alsoNamed(emails, controls, emailName).filter(
      (ref) => !hidden.has(ref)
    ),
    challenge: nodes.some(
      (node, index) =>
        shown[index] === true &&
        (node.role === 'iframe' ||
          node.role === 'checkbox' ||
          node.role === 'text' ||
          node.role === 'heading') &&
        challenge.test(`${node.name} ${node.value}`)
    ),
    // Only compared: a digest, so no page text travels in it.
    // Transient focus (`active`) is excluded so focus flips don't mask no-progress loops.
    fingerprint: digest([
      url,
      controls.map((control) => [
        control.ref,
        control.name,
        control.value,
        control.states.filter((state) => state !== 'active'),
      ]),
      text,
    ]),
  };
};

/** What the session can tell a field takes from its attributes. */
export type FieldKind = 'password' | 'code' | 'email';

/** Refs of the editable fields in view, whose attributes the session checks for their kind. */
export const fieldRefs = (
  snapshot: string,
  viewport: Viewport
): readonly string[] =>
  controlsOf(parseSnapshot(snapshot), viewport)
    .filter((control) => control.operations.includes('TYPE_TEXT'))
    .map((control) => control.ref);
