import { err, ok, type Result } from 'neverthrow';
import { match } from 'ts-pattern';
import type { ArtifactKind } from './artifact-document';

/**
 * Edits one element of an artifact's source, found by where it sits: the
 * indexes of its element children, from the slide's `<section>`, a design
 * component's `<x-dc>` or a page's `<body>`. Everything else in the source
 * stays as it was written, `{{holes}}` included.
 */

export type ElementPath = readonly number[];

/**
 * Where an element of a slide or page sits in its source, written on it in
 * the frame while the artifact is edited (`0.2.1`). An element the
 * artifact's own scripts add has none, so it is never taken for one the
 * source holds.
 */
export const SOURCE_PATH_ATTRIBUTE = 'data-macro-at';

/** Mark every element below `root` with where it sits below it. */
export function stampSourcePaths(root: Element, path: ElementPath = []) {
  Array.from(root.children).forEach((child, index) => {
    const at = [...path, index];
    child.setAttribute(SOURCE_PATH_ATTRIBUTE, at.join('.'));
    stampSourcePaths(child, at);
  });
}

/** What the editing script reports about the element the person picked. */
export interface PickedElement {
  path: ElementPath;
  /** It stands for a component imported in this place. */
  imported: boolean;
  tag: string;
  /** Its words can be retyped in place. */
  editable: boolean;
  /** In the frame's own pixels, before it is scaled to fit. */
  rect: { x: number; y: number; width: number; height: number };
  /** Its computed styles, by dashed property name. */
  styles: Readonly<Record<string, string>>;
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
  !!value && typeof value === 'object';

/** Read a report from the frame, which may say anything: keep what fits. */
export function readPickedElement(value: unknown): PickedElement | undefined {
  if (!isRecord(value)) return undefined;

  const { path, rect, styles } = value;
  if (
    !Array.isArray(path) ||
    !path.every((index) => Number.isInteger(index) && index >= 0) ||
    !isRecord(rect) ||
    !isRecord(styles)
  )
    return undefined;

  const number = (key: string) =>
    typeof rect[key] === 'number' && Number.isFinite(rect[key])
      ? (rect[key] as number)
      : 0;
  return {
    path,
    imported: value.imported === true,
    tag: typeof value.tag === 'string' ? value.tag : '',
    editable: value.editable === true,
    rect: {
      x: number('x'),
      y: number('y'),
      width: number('width'),
      height: number('height'),
    },
    styles: Object.fromEntries(
      Object.entries(styles).filter(
        (entry): entry is [string, string] => typeof entry[1] === 'string'
      )
    ),
  };
}

export type ElementEdit =
  /** A CSS property, in its dashed spelling; null removes it. */
  | { kind: 'style'; property: string; value: string | null }
  /** An attribute; null removes it. */
  | { kind: 'attribute'; name: string; value: string | null }
  /** Replaces the element's content with the edited markup. */
  | { kind: 'content'; html: string }
  /** Keeps attributes and content under another tag. */
  | { kind: 'tag'; tag: string }
  | { kind: 'remove' }
  | { kind: 'duplicate' };

export type SourceEditError =
  | { kind: 'malformed' }
  | { kind: 'not-found' }
  /** Its text is written by the component's logic, so it can't be retyped. */
  | { kind: 'bound' }
  /**
   * The words it showed are not its source's: a script wrote them, or put a
   * copy with other words in its place.
   */
  | { kind: 'scripted' }
  | { kind: 'invalid' }
  /** The source would pass the length an artifact may be written at. */
  | { kind: 'too-large' };

/** What the person is told when a change cannot be made. */
export const sourceEditMessage = (error: SourceEditError) =>
  match(error)
    .with(
      { kind: 'bound' },
      () => "These words come from the component's data."
    )
    .with({ kind: 'scripted' }, () => 'These words are written by a script.')
    .with(
      { kind: 'too-large' },
      () => 'That would make this artifact too large.'
    )
    .with(
      { kind: 'malformed' },
      { kind: 'not-found' },
      { kind: 'invalid' },
      () => 'That change could not be made.'
    )
    .exhaustive();

const TAG = /^[a-z][a-z0-9-]*$/;
const RUNTIME_ATTRIBUTE = /^data-dc-|^data-macro-at$|^contenteditable$/i;

interface ParsedSource {
  root: Element;
  serialize: () => string;
}

function parseSource(
  html: string,
  kind: ArtifactKind
): ParsedSource | undefined {
  if (kind === 'slide') {
    const template = document.createElement('template');
    template.innerHTML = html;
    const root = template.content.querySelector('section');
    return root ? { root, serialize: () => template.innerHTML } : undefined;
  }

  const parsed = new DOMParser().parseFromString(html, 'text/html');
  const root =
    kind === 'component' ? parsed.querySelector('x-dc') : parsed.body;
  if (!root) return undefined;

  return {
    root,
    serialize: () => `<!doctype html>\n${parsed.documentElement.outerHTML}`,
  };
}

/** The element at a path below `root`, or the root for an empty path. */
export function elementAt(root: Element, path: ElementPath) {
  let element: Element | undefined = root;
  for (const index of path) {
    element = element?.children[index];
    if (!element) return undefined;
  }

  return element;
}

/**
 * Split a style attribute into declarations at the semicolons that end them,
 * not those inside brackets, quotes or `{{holes}}`.
 */
export function styleDeclarations(style: string): string[] {
  const declarations: string[] = [];
  let depth = 0;
  let quote: string | undefined;
  let start = 0;

  for (let index = 0; index < style.length; index++) {
    const character = style[index]!;
    if (quote) {
      if (character === quote) quote = undefined;
    } else if (character === '"' || character === "'") quote = character;
    else if (character === '(' || character === '{') depth++;
    else if (character === ')' || character === '}')
      depth = Math.max(0, depth - 1);
    else if (character === ';' && depth === 0) {
      declarations.push(style.slice(start, index));
      start = index + 1;
    }
  }
  declarations.push(style.slice(start));

  return declarations.map((part) => part.trim()).filter(Boolean);
}

const propertyOf = (declaration: string) =>
  declaration.slice(0, declaration.indexOf(':')).trim().toLowerCase();

const SIDES = ['top', 'right', 'bottom', 'left'] as const;
const CORNERS = ['top-left', 'top-right', 'bottom-right', 'bottom-left'];

/** What a shorthand replaces, so setting it leaves no stale longhand behind. */
const LONGHANDS: Readonly<Record<string, readonly string[]>> = {
  padding: [
    ...SIDES.map((side) => `padding-${side}`),
    'padding-block',
    'padding-inline',
  ],
  margin: [
    ...SIDES.map((side) => `margin-${side}`),
    'margin-block',
    'margin-inline',
  ],
  border: [
    'border-width',
    'border-style',
    'border-color',
    ...SIDES.flatMap((side) => [
      `border-${side}`,
      `border-${side}-width`,
      `border-${side}-style`,
      `border-${side}-color`,
    ]),
  ],
  'border-radius': CORNERS.map((corner) => `border-${corner}-radius`),
  background: [
    'background-color',
    'background-image',
    'background-position',
    'background-size',
    'background-repeat',
  ],
};

/** The style attribute with one property set, replaced or removed. */
export function withStyleProperty(
  style: string,
  property: string,
  value: string | null
): string {
  const name = property.trim().toLowerCase();
  const replaced = new Set([name, ...(LONGHANDS[name] ?? [])]);
  const declarations = styleDeclarations(style).filter(
    (declaration) => !replaced.has(propertyOf(declaration))
  );
  if (value !== null && value.trim())
    declarations.push(`${name}: ${value.trim()}`);

  return declarations.join('; ');
}

/** The value a style attribute gives one property, as written. */
export function styleProperty(style: string, property: string) {
  const name = property.trim().toLowerCase();
  const declaration = styleDeclarations(style).find(
    (part) => propertyOf(part) === name
  );
  return declaration?.slice(declaration.indexOf(':') + 1).trim();
}

/** Classes the slide runtime gives a fragment as it reveals it. */
const FRAGMENT_CLASSES = ['visible', 'current-fragment'];

/** Markup a frame reported, without what the runtimes and the editor added. */
function cleanContent(html: string, kind: ArtifactKind) {
  const template = document.createElement('template');
  template.innerHTML = html;
  for (const element of template.content.querySelectorAll('*')) {
    for (const attribute of Array.from(element.attributes)) {
      if (RUNTIME_ATTRIBUTE.test(attribute.name))
        element.removeAttribute(attribute.name);
    }
  }
  // Icons and connectors draw their own pictures when the slide loads.
  for (const drawn of template.content.querySelectorAll(
    'x-icon > svg, x-connector > svg'
  ))
    drawn.remove();
  // A slide's fragments are revealed again each time it loads.
  if (kind === 'slide') {
    for (const fragment of template.content.querySelectorAll('.fragment'))
      fragment.classList.remove(...FRAGMENT_CLASSES);
  }

  return template.innerHTML;
}

/**
 * Markup as retyping carries it into the source: its elements, attributes
 * and words, without what the runtimes and the editor add, and with each
 * style as the declarations it makes, whichever way it is spelled.
 */
function contentShape(html: string, kind: ArtifactKind) {
  const template = document.createElement('template');
  template.innerHTML = cleanContent(html, kind);
  for (const element of template.content.querySelectorAll('[style]')) {
    if (!(element instanceof HTMLElement || element instanceof SVGElement))
      continue;
    const { style } = element;
    const declarations = Array.from(
      style,
      (name) =>
        `${name}: ${style.getPropertyValue(name)}${
          style.getPropertyPriority(name) ? ' !important' : ''
        }`
    ).sort();
    element.setAttribute('style', declarations.join('; '));
  }
  return template.innerHTML;
}

/**
 * Whether content a frame shows is what its source writes there: retyping
 * what the source does not hold would write a script's words into it.
 */
export const showsSourceContent = (
  shown: string,
  written: string,
  kind: ArtifactKind
) => contentShape(shown, kind) === contentShape(written, kind);

function retag(element: Element, tag: string) {
  const replacement = element.ownerDocument.createElement(tag);
  for (const attribute of Array.from(element.attributes))
    replacement.setAttribute(attribute.name, attribute.value);
  replacement.append(...element.childNodes);
  element.replaceWith(replacement);
}

function apply(
  element: Element,
  root: Element,
  edit: ElementEdit,
  kind: ArtifactKind
): Result<void, SourceEditError> {
  // The container itself can be restyled, never removed or retagged.
  const isRoot = element === root;

  if (edit.kind === 'style') {
    const style = withStyleProperty(
      element.getAttribute('style') ?? '',
      edit.property,
      edit.value
    );
    if (style) element.setAttribute('style', style);
    else element.removeAttribute('style');
    return ok(undefined);
  }

  if (edit.kind === 'attribute') {
    if (!/^[a-z_:][a-z0-9_.:-]*$/i.test(edit.name) || /^on/i.test(edit.name))
      return err({ kind: 'invalid' });
    if (edit.value === null) element.removeAttribute(edit.name);
    else element.setAttribute(edit.name, edit.value);
    return ok(undefined);
  }

  if (edit.kind === 'content') {
    if (kind === 'component' && element.innerHTML.includes('{{'))
      return err({ kind: 'bound' });
    element.innerHTML = cleanContent(edit.html, kind);
    return ok(undefined);
  }

  if (isRoot) return err({ kind: 'invalid' });

  if (edit.kind === 'tag') {
    if (!TAG.test(edit.tag)) return err({ kind: 'invalid' });
    retag(element, edit.tag);
  } else if (edit.kind === 'remove') element.remove();
  else element.after(element.cloneNode(true));

  return ok(undefined);
}

/** The source with one element edited. */
export function editArtifactElement(
  html: string,
  kind: ArtifactKind,
  path: ElementPath,
  edit: ElementEdit
): Result<string, SourceEditError> {
  const parsed = parseSource(html, kind);
  if (!parsed) return err({ kind: 'malformed' });

  const element = elementAt(parsed.root, path);
  if (!element) return err({ kind: 'not-found' });

  return apply(element, parsed.root, edit, kind).map(parsed.serialize);
}

/**
 * The source with markup added at the end of its container, and where the
 * first element it added now sits.
 */
export function appendToArtifact(
  html: string,
  kind: ArtifactKind,
  markup: string
): Result<{ html: string; path: ElementPath }, SourceEditError> {
  const parsed = parseSource(html, kind);
  if (!parsed) return err({ kind: 'malformed' });

  const template = parsed.root.ownerDocument.createElement('template');
  template.innerHTML = markup;
  const first = template.content.firstElementChild;
  if (!first) return err({ kind: 'invalid' });

  // Before the speaker notes, which stay the slide's last child.
  const notes =
    kind === 'slide' ? parsed.root.querySelector(':scope > aside') : null;
  if (notes) notes.before(template.content);
  else parsed.root.append(template.content);

  const index = Array.prototype.indexOf.call(parsed.root.children, first);
  return ok({ html: parsed.serialize(), path: [index] });
}

/** What an element's source says, for the properties panel. */
export interface SourceElement {
  tag: string;
  /** The style attribute as written. */
  style: string;
  attributes: Readonly<Record<string, string>>;
  /** Its text comes from the component's logic. */
  bound: boolean;
  /**
   * The tags of the children of each element on the way to it, its own
   * siblings last: an element added or removed on the way changes it.
   */
  shape: string;
}

export function sourceElement(
  html: string,
  kind: ArtifactKind,
  path: ElementPath
): SourceElement | undefined {
  const parsed = parseSource(html, kind);
  const element = parsed && elementAt(parsed.root, path);
  if (!element) return undefined;

  return {
    tag: element.localName,
    shape: path
      .map((_, depth) =>
        Array.from(
          elementAt(parsed.root, path.slice(0, depth))?.children ?? [],
          (child) => child.localName
        ).join(' ')
      )
      .join('/'),
    style: element.getAttribute('style') ?? '',
    attributes: Object.fromEntries(
      Array.from(element.attributes, (attribute) => [
        attribute.name,
        attribute.value,
      ])
    ),
    bound: kind === 'component' && element.innerHTML.includes('{{'),
  };
}

/** An element's content as its source writes it. */
export function sourceContent(
  html: string,
  kind: ArtifactKind,
  path: ElementPath
): string | undefined {
  const parsed = parseSource(html, kind);
  return parsed ? elementAt(parsed.root, path)?.innerHTML : undefined;
}

/**
 * The colour a slide's own style gives its background, if it writes one; a
 * background set by the deck's stylesheet is not read here.
 */
export function slideBackground(html: string): string | undefined {
  const style = parseSource(html, 'slide')?.root.getAttribute('style') ?? '';
  const color =
    styleProperty(style, 'background-color') ??
    styleProperty(style, 'background');
  return color && !/\b(?:url|gradient)\(/i.test(color) ? color : undefined;
}
