import { ARTIFACT_HTML_MAX_LENGTH } from '@macro-inc/graphics';
import { ARTIFACT_LIBRARY_ENTRY_MAX_LENGTH } from '@macro-inc/graphics/loro';
import { err, ok, type Result } from 'neverthrow';
import {
  parseDesignComponent,
  withDesignComponentName,
  withRenamedComponents,
} from './design-component';
import { deckStyleName, SLIDE_SIZES, withDeckStyle } from './slide-document';

/**
 * Reads a slide deck or a design canvas from its project files into what a
 * canvas holds: artifacts with a place and a size, headings, and the deck's
 * shared style. It builds nothing and uploads nothing.
 */

export interface ImportedArtifact {
  title: string;
  html: string;
  x: number;
  y: number;
  width: number;
  height: number;
  designWidth: number;
  designHeight: number;
}

export interface ImportedHeading {
  text: string;
  x: number;
  y: number;
}

export interface ArtifactImport {
  kind: 'deck' | 'design';
  title: string | undefined;
  /** In presentation order. */
  artifacts: ImportedArtifact[];
  headings: ImportedHeading[];
  /** The deck's shared style, with its web fonts imported at the top. */
  deckStyle: string | undefined;
  /** Ids of the uploaded images the artifacts name. */
  imageIds: string[];
}

export type ArtifactImportError =
  | { kind: 'no-index' }
  | { kind: 'invalid-index'; path: string }
  | { kind: 'empty' }
  /** What `name` holds is past what a canvas takes. */
  | { kind: 'too-large'; name: string };

export type ArtifactImportResult = Result<ArtifactImport, ArtifactImportError>;

const DECK_INDEX = 'deck.json';
const DESIGN_INDEX = 'canvas.json';
const UPLOADED_IMAGE = /\/_blob\/([0-9a-f]{32})/g;
const FONT_STYLESHEET =
  /^https:\/\/fonts\.googleapis\.com\/css2?\?[^"'()\s\\]+$/;

/** Slides sit in a row on the canvas, as a deck's canvas view lays them out. */
const SLIDE_GAP = 160;

const record = (value: unknown): Record<string, unknown> | undefined =>
  value && typeof value === 'object' && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;

const text = (value: unknown) =>
  typeof value === 'string' ? value : undefined;
const number = (value: unknown) =>
  typeof value === 'number' && Number.isFinite(value) ? value : undefined;

function parseIndex(source: string): Record<string, unknown> | undefined {
  try {
    return record(JSON.parse(source));
  } catch {
    return undefined;
  }
}

/**
 * Files keyed by their path inside the project. A picked folder can be the
 * project folder or any folder above it, so the path is cut at the index file.
 */
function projectFiles(files: Readonly<Record<string, string>>, index: string) {
  const indexPath = Object.keys(files)
    .filter((path) => path === index || path.endsWith(`/${index}`))
    .sort((a, b) => a.length - b.length)[0];
  if (indexPath === undefined) return undefined;

  const root = indexPath.slice(0, indexPath.length - index.length);
  const inside: Record<string, string> = {};
  for (const [path, content] of Object.entries(files)) {
    if (path.startsWith(root)) inside[path.slice(root.length)] = content;
  }

  return { path: indexPath, files: inside };
}

/** A path as the index writes it (`project/slides/a.html`), inside the project. */
const insideProject = (path: string) => path.replace(/^\/?(?:project\/)?/, '');

function imageIds(sources: readonly string[]) {
  const ids = new Set<string>();
  for (const source of sources) {
    for (const match of source.matchAll(UPLOADED_IMAGE)) ids.add(match[1]!);
  }

  return [...ids];
}

/** The deck's web fonts as imports, which must lead the sheet that holds them. */
function fontImports(faces: unknown): string {
  // A deck keys its faces by name; older decks listed them.
  const list = Array.isArray(faces)
    ? faces
    : Object.values(record(faces) ?? {});
  const links = list.flatMap((face) => {
    const href = text(record(face)?.href);
    return href && FONT_STYLESHEET.test(href) ? [href] : [];
  });
  return [...new Set(links)]
    .map((href) => `@import url("${href}");\n`)
    .join('');
}

function importDeck(
  path: string,
  files: Readonly<Record<string, string>>
): ArtifactImportResult {
  const index = parseIndex(files[DECK_INDEX] ?? '');
  const order = index?.order;
  if (!index || !Array.isArray(order))
    return err({ kind: 'invalid-index', path });

  const size = index.size === '4:3' ? SLIDE_SIZES['4:3'] : SLIDE_SIZES['16:9'];
  const shared = Array.isArray(record(index.format)?.shared)
    ? (record(index.format)?.shared as unknown[])
    : [];
  const styles = shared.flatMap((entry) => {
    const source = text(entry) && files[insideProject(text(entry)!)];
    return source ? [source] : [];
  });

  const slides = order.flatMap((id) => {
    const html = text(id) && files[`slides/${text(id)}.html`];
    return html ? [{ id: text(id)!, html }] : [];
  });
  if (!slides.length) return err({ kind: 'empty' });

  return ok({
    kind: 'deck',
    title: text(index.title),
    artifacts: slides.map(({ id, html }, position) => ({
      title: id,
      html,
      x: position * (size.width + SLIDE_GAP),
      y: 0,
      width: size.width,
      height: size.height,
      designWidth: size.width,
      designHeight: size.height,
    })),
    headings: [],
    deckStyle: `${fontImports(index.faces)}${styles.join('\n')}`,
    imageIds: imageIds([...styles, ...slides.map((slide) => slide.html)]),
  });
}

/** A design file's import name: its path in the project without the extension. */
const componentName = (path: string) =>
  path.replace(/\.dc\.html$/, '').replace(/\.html$/, '');

function importDesign(
  path: string,
  files: Readonly<Record<string, string>>
): ArtifactImportResult {
  const index = parseIndex(files[DESIGN_INDEX] ?? '');
  const boards = record(index?.boards);
  if (!index || !boards) return err({ kind: 'invalid-index', path });

  const listed = Array.isArray(index.order) ? index.order.flatMap(text) : [];
  const order = [
    ...listed.filter((board): board is string => !!board && board in boards),
    ...Object.keys(boards).filter((board) => !listed.includes(board)),
  ];
  const artifacts = order.flatMap((board): ImportedArtifact[] => {
    const html = files[insideProject(board)];
    const place = record(boards[board]);
    const width = number(place?.w);
    const height = number(place?.h);
    if (!html || !place || !width || !height || width <= 0 || height <= 0)
      return [];

    return [
      {
        title: text(place.title) ?? componentName(insideProject(board)),
        html: withDesignComponentName(
          html,
          componentName(insideProject(board))
        ),
        x: number(place.x) ?? 0,
        y: number(place.y) ?? 0,
        width,
        height,
        designWidth: width,
        designHeight: height,
      },
    ];
  });
  if (!artifacts.length) return err({ kind: 'empty' });

  const notes = record(index.notes) ?? {};
  const headings = Object.values(notes).flatMap((note): ImportedHeading[] => {
    const heading = record(note);
    const content = text(heading?.text);
    return heading && content
      ? [
          {
            text: content,
            x: number(heading.x) ?? 0,
            y: number(heading.y) ?? 0,
          },
        ]
      : [];
  });

  return ok({
    kind: 'design',
    title: text(index.title),
    artifacts,
    headings,
    deckStyle: undefined,
    imageIds: imageIds(artifacts.map((artifact) => artifact.html)),
  });
}

/** `files` maps each picked file's path to its text. */
export function readArtifactImport(
  files: Readonly<Record<string, string>>
): ArtifactImportResult {
  const deck = projectFiles(files, DECK_INDEX);
  if (deck) return importDeck(deck.path, deck.files);

  const design = projectFiles(files, DESIGN_INDEX);
  if (design) return importDesign(design.path, design.files);

  return err({ kind: 'no-index' });
}

/**
 * The import with each uploaded image it names pointed at `reference(id)`; an
 * image with no reference keeps its address and shows as missing.
 */
export function withImportedImages(
  value: ArtifactImport,
  reference: (id: string) => string | undefined
): ArtifactImport {
  const rewrite = (source: string) =>
    source.replace(
      UPLOADED_IMAGE,
      (address, id: string) => reference(id) ?? address
    );

  return {
    ...value,
    deckStyle:
      value.deckStyle === undefined ? undefined : rewrite(value.deckStyle),
    artifacts: value.artifacts.map((artifact) => ({
      ...artifact,
      html: rewrite(artifact.html),
    })),
  };
}

/**
 * A deck placed on a canvas whose library holds `styles` and whose slides name
 * the deck styles in `used`. Its style goes under a name of its own when the
 * canvas already has a deck that looks different, and its slides name that
 * style, so the slides already there keep their look.
 */
export function placeDeckStyle(
  value: ArtifactImport,
  styles: Readonly<Record<string, string>>,
  used: readonly string[] = []
): {
  value: ArtifactImport;
  style: { name: string; source: string } | undefined;
} {
  const source = value.deckStyle;
  if (source === undefined) return { value, style: undefined };

  const name = deckStyleName(styles, source, used);
  return {
    value: {
      ...value,
      artifacts: value.artifacts.map((artifact) => ({
        ...artifact,
        html: withDeckStyle(artifact.html, name),
      })),
    },
    style: { name, source },
  };
}

/**
 * A design's components under names no other component on the canvas has,
 * since an import finds its component by name. A renamed board's imports of
 * the others follow it, so each board still shows its own project's parts.
 */
export function placeComponentNames(
  value: ArtifactImport,
  used: readonly string[]
): ArtifactImport {
  const names = value.artifacts.map(
    (artifact) => parseDesignComponent(artifact.html)?.name
  );
  const taken = new Set(used);
  const renames = new Map<string, string>();
  for (const name of names) {
    if (name === undefined || renames.has(name)) continue;
    if (!taken.has(name)) {
      taken.add(name);
      continue;
    }
    let count = 2;
    while (taken.has(`${name}-${count}`) || names.includes(`${name}-${count}`))
      count += 1;
    renames.set(name, `${name}-${count}`);
    taken.add(`${name}-${count}`);
  }
  if (!renames.size) return value;

  return {
    ...value,
    artifacts: value.artifacts.map((artifact) => ({
      ...artifact,
      html: withRenamedComponents(artifact.html, renames),
    })),
  };
}

/**
 * The import within what a canvas takes: artifacts too long to write are left
 * out and named, and a deck whose style is too long for the library is
 * refused, since its slides would not look like themselves without it.
 */
export function withinCanvasLimits(
  value: ArtifactImport
): Result<{ value: ArtifactImport; leftOut: string[] }, ArtifactImportError> {
  if ((value.deckStyle?.length ?? 0) > ARTIFACT_LIBRARY_ENTRY_MAX_LENGTH)
    return err({ kind: 'too-large', name: "The deck's style" });

  const artifacts = value.artifacts.filter(
    (artifact) => artifact.html.length <= ARTIFACT_HTML_MAX_LENGTH
  );
  if (!artifacts.length)
    return err({ kind: 'too-large', name: 'Every slide or artboard' });
  const kept = artifacts.map((artifact) => artifact.html);
  return ok({
    value: {
      ...value,
      artifacts,
      // Only what is kept needs its images stored.
      imageIds: imageIds(
        value.deckStyle === undefined ? kept : [value.deckStyle, ...kept]
      ),
    },
    leftOut: value.artifacts
      .filter((artifact) => artifact.html.length > ARTIFACT_HTML_MAX_LENGTH)
      .map((artifact) => artifact.title),
  });
}
