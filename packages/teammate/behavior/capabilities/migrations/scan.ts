/**
 * Migrations on disk: the runtime package's (the source, with no state) and
 * the brain's (a staged copy, or the record of an answer).
 */
import type { Disk } from '../../context/disk.ts';
import { settings } from './config.ts';
import {
  type Document,
  folderOf,
  type Manifest,
  readManifest,
} from './manifest.ts';

/** One migration's folder, read. */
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

export type Valid = Extract<Found, { readonly kind: 'valid' }>;

/** What reading migrations needs. */
export type Reads = {
  readonly disk: Pick<Disk, 'list' | 'read'>;
  readonly join: (...parts: readonly string[]) => string;
};

const numbered = /^\d+$/;

/** The folder `folder` under `directory`, read; undefined when it has no manifest. */
export const readFolder = async (
  { disk, join }: Reads,
  directory: string,
  folder: string
): Promise<Found | undefined> => {
  const path = join(directory, folder);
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

/** Every numbered folder with a manifest under `directory`, in number order. */
export const scan = async (
  reads: Reads,
  directory: string
): Promise<readonly Found[]> => {
  const folders = (await reads.disk.list(directory))
    .filter((name) => numbered.test(name))
    .sort((a, b) => Number(a) - Number(b));
  const found = await Promise.all(
    folders.map((folder) => readFolder(reads, directory, folder))
  );
  return found.flatMap((one) => (one === undefined ? [] : [one]));
};
