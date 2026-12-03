import { beginInteraction } from '@app/observability/flow';
import {
  type GraphicsDocument,
  insertShapesCommand,
  layoutBounds,
  presentationOrder,
  sortKeysBetween,
} from '@macro-inc/graphics';
import type { ArtifactLibraryEdit } from '@macro-inc/graphics/loro';
import { err, ok, type Result, ResultAsync } from 'neverthrow';
import { createSignal } from 'solid-js';
import { staticImageReference } from '../core/artifact-document';
import {
  type ArtifactImport,
  type ArtifactImportError,
  readArtifactImport,
  withImportedImages,
} from '../core/artifact-import';
import { DECK_STYLE } from '../core/slide-document';
import { plainRichText } from '../core/text-codec';
import type { CanvasState } from './create-canvas-state';

const TEXT_FILE = /\.(?:json|css|html)$/i;
/** An uploaded image is saved under the id its artboards name it by. */
const IMAGE_FILE = /(?:^|\/)([0-9a-f]{32})\.(?:png|jpe?g|webp|gif|svg|avif)$/i;
const HEADING_FONT_SIZE = 72;
/** Room left between what is on the canvas and what is imported beside it. */
const IMPORT_GAP = 400;
const UPLOADS_AT_ONCE = 6;
/** What a picked archive may hold, so a hostile one cannot fill memory. */
const ARCHIVE_ENTRY_LIMIT = 25 * 1024 * 1024;
const ARCHIVE_TOTAL_LIMIT = 200 * 1024 * 1024;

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
  | { kind: 'unreadable' };

export interface ArtifactImportSource {
  /** Stores an image and returns the id it is served under. */
  uploadImage: (file: File) => Promise<string | undefined>;
  /** Absent where the canvas cannot be edited. */
  editLibrary: () => ((edit: ArtifactLibraryEdit) => void) | undefined;
}

const path = (file: File) => file.webkitRelativePath || file.name;
const isArchive = (file: File) => /\.zip$/i.test(file.name);

/** The files of a zip archive the person downloaded a project as. */
async function archiveEntries(archive: File): Promise<ImportEntry[]> {
  const { unzipSync } = await import('fflate');
  let total = 0;
  const unzipped = unzipSync(new Uint8Array(await archive.arrayBuffer()), {
    filter: (entry) => {
      const wanted =
        (TEXT_FILE.test(entry.name) || IMAGE_FILE.test(entry.name)) &&
        entry.originalSize <= ARCHIVE_ENTRY_LIMIT &&
        total + entry.originalSize <= ARCHIVE_TOTAL_LIMIT;
      if (wanted) total += entry.originalSize;
      return wanted;
    },
  });
  return Object.entries(unzipped).map(([name, bytes]) => {
    const extension = name.split('.').pop()?.toLowerCase() ?? '';
    return {
      path: name,
      file: new File([bytes], name.split('/').pop() ?? name, {
        type: IMAGE_TYPES[extension] ?? 'text/plain',
      }),
    };
  });
}

async function importEntries(files: readonly File[]) {
  const entries: ImportEntry[] = [];
  for (const file of files) {
    if (isArchive(file)) entries.push(...(await archiveEntries(file)));
    else entries.push({ path: path(file), file });
  }
  return entries;
}

async function readTextFiles(entries: readonly ImportEntry[]) {
  const texts = entries.filter((entry) => TEXT_FILE.test(entry.path));
  const contents = await Promise.all(texts.map((entry) => entry.file.text()));
  return Object.fromEntries(
    texts.map((entry, index) => [entry.path, contents[index]!])
  );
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

/**
 * Brings a slide deck or a design canvas, picked as its project files, onto
 * the canvas: each slide or artboard as an artifact, in one undo step.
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

  function insert(value: ArtifactImport) {
    const document = state.editor.document;
    const offset = importOffset(document, value);
    const last = presentationOrder(document).at(-1)?.geometry.presentOrder;
    const orders = sortKeysBetween(last ?? null, null, value.artifacts.length);

    const headings = value.headings.map((heading) => ({
      item: state.text.heading(plainRichText(heading.text), HEADING_FONT_SIZE),
      point: { x: heading.x + offset.x, y: heading.y + offset.y },
    }));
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

    state.chooseTool('select');
    state.editor.execute(insertShapesCommand, [...headings, ...artifacts]);
    state.editor.selectMany(artifacts.map(({ item }) => item.id));
  }

  async function importFiles(
    files: readonly File[]
  ): Promise<Result<ArtifactImport, ArtifactImportFailure>> {
    const editLibrary = source.editLibrary();
    if (!editLibrary) return err({ kind: 'read-only' });

    const interaction = beginInteraction('canvas.artifact.import', {
      attributes: { 'import.file_count': files.length },
    });
    setBusy(true);
    try {
      const entries = await ResultAsync.fromPromise(
        importEntries(files),
        () => ({ kind: 'unreadable' as const })
      );
      if (entries.isErr()) {
        interaction.span.setAttr('import.outcome', entries.error.kind);
        return err(entries.error);
      }
      const read = readArtifactImport(await readTextFiles(entries.value));
      if (read.isErr()) {
        interaction.span.setAttr('import.outcome', read.error.kind);
        return err(read.error);
      }

      const references = await uploadImages(entries.value, read.value.imageIds);
      const value = withImportedImages(read.value, (id) => references.get(id));
      if (value.deckStyle !== undefined)
        editLibrary({
          kind: 'styles',
          name: DECK_STYLE,
          source: value.deckStyle,
        });
      insert(value);

      interaction.span.setAttr('import.outcome', 'imported');
      interaction.span.setAttr('import.kind', value.kind);
      interaction.span.setAttr('import.artifact_count', value.artifacts.length);
      interaction.span.setAttr('import.image_count', references.size);
      return ok(value);
    } finally {
      setBusy(false);
      interaction.end();
    }
  }

  return { busy, importFiles };
}
export type ArtifactImportState = ReturnType<typeof createArtifactImport>;
