import { beginInteraction } from '@app/observability/flow';
import {
  type GraphicsDocument,
  insertShapesCommand,
  layoutBounds,
  presentationOrder,
  sortKeysBetween,
} from '@macro-inc/graphics';
import type {
  ArtifactLibrary,
  ArtifactLibraryEdit,
} from '@macro-inc/graphics/loro';
import type { Span } from '@macro-inc/observability';
import { err, ok, type Result, ResultAsync } from 'neverthrow';
import { createSignal } from 'solid-js';
import { artifactKind, staticImageReference } from '../core/artifact-document';
import {
  type ArtifactImport,
  type ArtifactImportError,
  placeComponentNames,
  placeDeckStyle,
  readArtifactImport,
  withImportedImages,
  withinCanvasLimits,
} from '../core/artifact-import';
import { parseDesignComponent } from '../core/design-component';
import type { ImportedNote } from '../core/design-notes';
import { slideDeckStyle } from '../core/slide-document';
import { styledRichText, validCanvasText } from '../core/text-codec';
import type { CanvasState } from './create-canvas-state';

const TEXT_FILE = /\.(?:json|css|html)$/i;
/** An uploaded image is saved under the id its artboards name it by. */
const IMAGE_FILE = /(?:^|\/)([0-9a-f]{32})\.(?:png|jpe?g|webp|gif|svg|avif)$/i;
/** A sticky note's text keeps this far from its paper's edges. */
const STICKY_PADDING = 12;
const STICKY_RADIUS = 2;
/** Room left between what is on the canvas and what is imported beside it. */
const IMPORT_GAP = 400;
const UPLOADS_AT_ONCE = 6;
/** What one import may read, so a hostile archive or a huge folder cannot fill memory. */
const ENTRY_LIMIT = 25 * 1024 * 1024;
const TOTAL_LIMIT = 200 * 1024 * 1024;

const IMAGE_TYPES: Readonly<Record<string, string>> = {
  png: 'image/png',
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  webp: 'image/webp',
  gif: 'image/gif',
  svg: 'image/svg+xml',
  avif: 'image/avif',
};

/** A picked file, or a file inside a picked archive, by its project path. */
interface ImportEntry {
  path: string;
  file: File;
}

const NO_FILL = {
  fill: 'transparent',
  stroke: 'transparent',
  strokeWidth: 0,
  opacity: 1,
};

export type ArtifactImportFailure =
  | ArtifactImportError
  | { kind: 'read-only' }
  /** A picked archive could not be opened. */
  | { kind: 'unreadable' }
  /** The project is a slide deck, and decks are not offered here. */
  | { kind: 'deck-not-offered' };

export interface ArtifactImportSource {
  /** Stores an image and returns the id it is served under. */
  uploadImage: (file: File) => Promise<string | undefined>;
  /** The canvas's shared styles and components. */
  library: () => ArtifactLibrary;
  /**
   * Whether slide decks may come in, once that is known; design canvases
   * always may.
   */
  decks: () => Promise<boolean>;
  /**
   * Makes a change to the scene with library edits in the same step of
   * history. Absent where the canvas cannot be edited.
   */
  editWith: () =>
    | ((edits: readonly ArtifactLibraryEdit[], change: () => void) => void)
    | undefined;
}

/** What was imported, and the artifacts too large to bring in. */
export interface ArtifactImported {
  value: ArtifactImport;
  leftOut: string[];
}

const path = (file: File) => file.webkitRelativePath || file.name;
const isArchive = (file: File) => /\.zip$/i.test(file.name);
const isProjectFile = (name: string) =>
  TEXT_FILE.test(name) || IMAGE_FILE.test(name);

/**
 * The files of a zip archive the person downloaded a project as, up to
 * `budget` bytes expanded: what the import before it read counts too.
 */
async function archiveEntries(
  archive: File,
  budget: number
): Promise<ImportEntry[]> {
  const { unzipSync } = await import('fflate');
  let total = 0;
  const unzipped = unzipSync(new Uint8Array(await archive.arrayBuffer()), {
    filter: (entry) => {
      // An entry stored as it is comes out at its stored size, whatever size
      // it declares, so the larger of the two counts.
      const size = Math.max(entry.size, entry.originalSize);
      const wanted =
        isProjectFile(entry.name) &&
        size <= ENTRY_LIMIT &&
        total + size <= budget;
      if (wanted) total += size;
      return wanted;
    },
  });
  // What came out is checked again: an archive's own sizes can be false.
  let kept = 0;
  return Object.entries(unzipped).flatMap(([name, bytes]) => {
    if (bytes.length > ENTRY_LIMIT || kept + bytes.length > budget) return [];
    kept += bytes.length;
    const extension = name.split('.').pop()?.toLowerCase() ?? '';
    return [
      {
        path: name,
        file: new File([bytes], name.split('/').pop() ?? name, {
          type: IMAGE_TYPES[extension] ?? 'text/plain',
        }),
      },
    ];
  });
}

async function importEntries(
  files: readonly File[]
): Promise<Result<ImportEntry[], ArtifactImportFailure>> {
  const entries: ImportEntry[] = [];
  // One budget for the whole import, archives expanded included: a file that
  // does not fit what is left is skipped, and what comes after it may still.
  // A picked folder can hold anything, so only a project's files count.
  let used = 0;
  for (const file of files) {
    if (!isArchive(file)) {
      const entry = { path: path(file), file };
      const fits =
        isProjectFile(entry.path) &&
        file.size <= ENTRY_LIMIT &&
        used + file.size <= TOTAL_LIMIT;
      if (fits) {
        used += file.size;
        entries.push(entry);
      }
      continue;
    }
    if (file.size > TOTAL_LIMIT)
      return err({ kind: 'too-large', name: file.name });
    if (used >= TOTAL_LIMIT) continue;
    const unzipped = await ResultAsync.fromPromise(
      archiveEntries(file, TOTAL_LIMIT - used),
      () => ({ kind: 'unreadable' as const })
    );
    if (unzipped.isErr()) return err(unzipped.error);
    for (const entry of unzipped.value) used += entry.file.size;
    entries.push(...unzipped.value);
  }
  return ok(entries);
}

async function readTextFiles(entries: readonly ImportEntry[]) {
  const texts = entries.filter((entry) => TEXT_FILE.test(entry.path));
  const contents = await Promise.all(texts.map((entry) => entry.file.text()));
  return Object.fromEntries(
    texts.map((entry, index) => [entry.path, contents[index]!])
  );
}

/** The picked files, and the project they hold. */
async function readProject(
  files: readonly File[],
  span: Span
): Promise<
  Result<
    { entries: ImportEntry[]; value: ArtifactImport },
    ArtifactImportFailure
  >
> {
  const entries = await importEntries(files);
  if (entries.isErr()) return err(entries.error);
  span.setAttr('import.entry_count', entries.value.length);

  const texts = await ResultAsync.fromPromise(
    readTextFiles(entries.value),
    () => ({ kind: 'unreadable' as const })
  );
  if (texts.isErr()) return err(texts.error);
  return readArtifactImport(texts.value).map((value) => ({
    entries: entries.value,
    value,
  }));
}

/** Where imported content goes: its own coordinates, moved clear of the scene. */
function importOffset(document: GraphicsDocument, value: ArtifactImport) {
  const scene = layoutBounds(document, document.rootId);
  if (!scene.width && !scene.height) return { x: 0, y: 0 };

  const left = Math.min(...value.artifacts.map((artifact) => artifact.x));
  const top = Math.min(...value.artifacts.map((artifact) => artifact.y));
  return {
    x: scene.x + scene.width + IMPORT_GAP - left,
    y: scene.y - top,
  };
}

/** The deck styles the canvas's slides name, held in the library or not. */
const deckStylesInUse = (document: GraphicsDocument) =>
  Object.values(document.items).flatMap((item) =>
    item.type === 'artifact' && artifactKind(item.geometry.html) === 'slide'
      ? [slideDeckStyle(item.geometry.html)]
      : []
  );

/** The names the canvas's design components are imported by. */
const componentNamesInUse = (document: GraphicsDocument) =>
  Object.values(document.items).flatMap((item) => {
    if (item.type !== 'artifact') return [];
    const name = parseDesignComponent(item.geometry.html)?.name;
    return name === undefined ? [] : [name];
  });

/**
 * Brings a slide deck or a design canvas, picked as its project files, onto
 * the canvas: each slide or artboard as an artifact, with the deck's style,
 * in one undo step.
 */
export function createArtifactImport(
  state: CanvasState,
  source: ArtifactImportSource
) {
  const [busy, setBusy] = createSignal(false);

  async function uploadImages(
    entries: readonly ImportEntry[],
    ids: readonly string[]
  ) {
    const wanted = new Set(ids);
    const images = entries.flatMap(({ path: name, file }) => {
      const id = IMAGE_FILE.exec(name)?.[1]?.toLowerCase();
      return id && wanted.has(id) ? [{ id, file }] : [];
    });

    const references = new Map<string, string>();
    for (let start = 0; start < images.length; start += UPLOADS_AT_ONCE) {
      const batch = images.slice(start, start + UPLOADS_AT_ONCE);
      // An image that fails to upload leaves its reference as it was.
      const stored = await Promise.all(
        batch.map(({ file }) =>
          ResultAsync.fromPromise(source.uploadImage(file), () => undefined)
        )
      );
      batch.forEach(({ id }, index) => {
        const storedId = stored[index]?.unwrapOr(undefined);
        if (storedId) references.set(id, staticImageReference(storedId));
      });
    }

    return references;
  }

  /**
   * A design's title or sticky note, as text or a box with its text inside;
   * none for text the canvas could not hold (too long, too many lines).
   */
  function noteItem(note: ImportedNote) {
    const content = styledRichText(
      note.text,
      note.kind === 'title' ? { bold: true, italic: note.italic } : note
    );
    if (!validCanvasText(content)) return undefined;

    if (note.kind === 'title') {
      let title = state.text.heading(content, note.fontSize);
      // A title runs no wider than it may: a longer one is set smaller.
      if (note.maxWidth && title.geometry.width > note.maxWidth)
        title = state.text.heading(
          content,
          Math.max(1, (note.fontSize * note.maxWidth) / title.geometry.width)
        );
      return note.color
        ? { ...title, appearance: { ...title.appearance, stroke: note.color } }
        : title;
    }

    const label = state.text.boxLabel(note.width, content, note.fontSize);
    return {
      id: crypto.randomUUID(),
      type: 'rectangle' as const,
      // A label takes the box's stroke as its colour; the box draws none.
      appearance: {
        fill: note.fill,
        stroke: note.color,
        strokeWidth: 0,
        opacity: 1,
        cornerRadius: STICKY_RADIUS,
      },
      geometry: {
        width: note.width,
        height: label.height + STICKY_PADDING * 2,
        label,
      },
    };
  }

  function insert(value: ArtifactImport) {
    const document = state.editor.document;
    const offset = importOffset(document, value);
    const last = presentationOrder(document).at(-1)?.geometry.presentOrder;
    const orders = sortKeysBetween(last ?? null, null, value.artifacts.length);

    const notes = value.notes.flatMap((note) => {
      const item = noteItem(note);
      return item
        ? [{ item, point: { x: note.x + offset.x, y: note.y + offset.y } }]
        : [];
    });
    const artifacts = value.artifacts.map((artifact, index) => ({
      item: {
        id: crypto.randomUUID(),
        type: 'artifact' as const,
        appearance: NO_FILL,
        geometry: {
          title: artifact.title,
          html: artifact.html,
          width: artifact.width,
          height: artifact.height,
          designWidth: artifact.designWidth,
          designHeight: artifact.designHeight,
          presentOrder: orders[index]!,
        },
      },
      point: { x: artifact.x + offset.x, y: artifact.y + offset.y },
    }));

    state.editor.execute(insertShapesCommand, [...notes, ...artifacts]);
    state.editor.selectMany(artifacts.map(({ item }) => item.id));
  }

  async function importFiles(
    files: readonly File[]
  ): Promise<Result<ArtifactImported, ArtifactImportFailure>> {
    const editWith = source.editWith();
    if (!editWith) return err({ kind: 'read-only' });

    const interaction = beginInteraction('canvas.artifact.import', {
      attributes: { 'import.file_count': files.length },
    });
    const fail = (failure: ArtifactImportFailure) => {
      interaction.span.setAttr('import.outcome', failure.kind);
      return err(failure);
    };
    setBusy(true);
    try {
      const read = await interaction.span.span(
        'canvas.artifact.import.read',
        (span) => readProject(files, span)
      );
      if (read.isErr()) return fail(read.error);
      if (
        read.value.value.kind === 'deck' &&
        !(await interaction.span.span('canvas.artifact.import.decks_flag', () =>
          source.decks()
        ))
      )
        return fail({ kind: 'deck-not-offered' });
      // What the canvas cannot take is refused before its images are stored.
      const fitting = withinCanvasLimits(read.value.value);
      if (fitting.isErr()) return fail(fitting.error);

      const references = await interaction.span.span(
        'canvas.artifact.import.upload_images',
        async (span) => {
          const ids = fitting.value.value.imageIds;
          span.setAttr('import.image_count', ids.length);
          const stored = await uploadImages(read.value.entries, ids);
          span.setAttr('import.stored_image_count', stored.size);
          return stored;
        }
      );
      const placed = placeDeckStyle(
        placeComponentNames(
          withImportedImages(fitting.value.value, (id) => references.get(id)),
          componentNamesInUse(state.editor.document)
        ),
        source.library().styles,
        deckStylesInUse(state.editor.document)
      );
      // Stored images and the deck's name make sources a little longer.
      const limited = withinCanvasLimits(placed.value);
      if (limited.isErr()) return fail(limited.error);

      const { value } = limited.value;
      const leftOut = [...fitting.value.leftOut, ...limited.value.leftOut];
      const style = placed.style;
      // Before the import's step: ending a text edit commits a step of its own.
      state.chooseTool('select');
      editWith(
        style
          ? [{ kind: 'styles', name: style.name, source: style.source }]
          : [],
        () => insert(value)
      );

      interaction.span.setAttr('import.outcome', 'imported');
      interaction.span.setAttr('import.kind', value.kind);
      interaction.span.setAttr('import.artifact_count', value.artifacts.length);
      interaction.span.setAttr('import.left_out_count', leftOut.length);
      return ok({ value, leftOut });
    } finally {
      setBusy(false);
      interaction.end();
    }
  }

  return { busy, importFiles };
}
export type ArtifactImportState = ReturnType<typeof createArtifactImport>;
