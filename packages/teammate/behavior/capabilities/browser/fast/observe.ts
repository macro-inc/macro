/**
 * One observation for the fast loop, from one AI snapshot with boxes: the
 * visible controls, the visible text, which fields take a secret, whether a
 * human check shows, and a fingerprint to tell whether a step changed
 * anything. Pure: the session reads the page, this reads the snapshot.
 */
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
  /** Refs of fields that take a password or a one-time code: never typed by a model. */
  readonly secrets: readonly string[];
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

/** Visible text in page order: what a text node or a heading says, or its name. */
const visibleText = (
  nodes: readonly SnapshotNode[],
  viewport: Viewport
): string => {
  const parts: string[] = [];
  let length = 0;
  for (const node of nodes) {
    if (!textRoles.has(node.role)) continue;
    // A bare text line has no box of its own: keep it, its parent was kept or not on its own.
    if (node.box !== undefined && !inView(node.box, viewport)) continue;
    const said = node.value !== '' ? node.value : node.name;
    if (said === '') continue;
    parts.push(said);
    length += said.length + 1;
    if (length >= mostText) break;
  }
  return parts.join('\n').slice(0, mostText);
};

const hash = (text: string): string => Bun.hash(text).toString(36);

/** Reads an observation off a snapshot taken with boxes. */
export const observe = ({
  url,
  title,
  snapshot,
  viewport,
  secrets,
}: {
  readonly url: string;
  readonly title: string;
  readonly snapshot: string;
  readonly viewport: Viewport;
  readonly secrets: readonly string[];
}): Observed => {
  const nodes = parseSnapshot(snapshot);
  const controls = controlsOf(nodes, viewport);
  const text = visibleText(nodes, viewport);
  return {
    url,
    title,
    viewport,
    controls,
    text,
    secrets,
    challenge: nodes.some(
      (node) =>
        (node.role === 'iframe' ||
          node.role === 'checkbox' ||
          node.role === 'text' ||
          node.role === 'heading') &&
        challenge.test(`${node.name} ${node.value}`)
    ),
    fingerprint: hash(
      JSON.stringify([
        url,
        controls.map((control) => [
          control.ref,
          control.name,
          control.value,
          control.states,
        ]),
        text,
      ])
    ),
  };
};

/** Refs of the editable fields in view, whose input type the session checks for secrets. */
export const fieldRefs = (
  snapshot: string,
  viewport: Viewport
): readonly string[] =>
  controlsOf(parseSnapshot(snapshot), viewport)
    .filter((control) => control.operations.includes('TYPE_TEXT'))
    .map((control) => control.ref);
