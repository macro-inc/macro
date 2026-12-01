/** The brain's migrations, read from `.migrations/<NN>/MIGRATION.md`. */
import type { Disk } from '../../context/disk.ts';
import { settings } from './config.ts';
import type { Migrations } from './context.ts';
import {
  type Document,
  folderOf,
  type Manifest,
  readManifest,
} from './manifest.ts';

/** One folder under `.migrations/`, read. */
export type Found =
  | {
      readonly kind: 'valid';
      readonly folder: string;
      /** The folder's absolute path. */
      readonly path: string;
      readonly manifest: Manifest;
      readonly document: Document;
    }
  | {
      readonly kind: 'invalid';
      readonly folder: string;
      readonly path: string;
      readonly error: string;
    };

/** What reading migrations needs. */
export type Reads = {
  readonly disk: Pick<Disk, 'list' | 'read'>;
  readonly join: (...parts: readonly string[]) => string;
  readonly migrations: Pick<Migrations, 'directory'>;
};

const numbered = /^\d+$/;

/** One migration's folder, read; undefined when it has no manifest. */
export const readFolder = async (
  { disk, join, migrations }: Reads,
  folder: string
): Promise<Found | undefined> => {
  const path = join(migrations.directory, folder);
  const text = await disk.read(join(path, settings.manifest));
  if (text === undefined) return undefined;
  const read = readManifest(text);
  if (read.kind === 'invalid')
    return { kind: 'invalid', folder, path, error: read.error };
  if (folderOf(read.manifest.number) !== folder)
    return {
      kind: 'invalid',
      folder,
      path,
      error: `its number, ${read.manifest.number}, is not its folder's`,
    };
  return {
    kind: 'valid',
    folder,
    path,
    manifest: read.manifest,
    document: read.document,
  };
};

/** Every numbered folder with a manifest, in number order. */
export const scan = async (reads: Reads): Promise<readonly Found[]> => {
  const folders = (await reads.disk.list(reads.migrations.directory))
    .filter((name) => numbered.test(name))
    .sort((a, b) => Number(a) - Number(b));
  const found = await Promise.all(
    folders.map((folder) => readFolder(reads, folder))
  );
  return found.flatMap((one) => (one === undefined ? [] : [one]));
};
