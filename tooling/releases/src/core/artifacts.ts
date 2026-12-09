import type { z } from 'zod';
import {
  ChecksumMismatchError,
  type LocalFile,
  type LocalFiles,
  ManifestValidationError,
  type PointerUploadOp,
  type Promotion,
} from './types.ts';

const mediaTypes = [
  ['.dmg', 'application/x-apple-diskimage'],
  ['.AppImage', 'application/vnd.appimage'],
  ['.exe', 'application/vnd.microsoft.portable-executable'],
  ['.apk', 'application/vnd.android.package-archive'],
  ['.tar.gz', 'application/gzip'],
  ['.tar.bz2', 'application/x-bzip2'],
  ['.zip', 'application/zip'],
  ['.json', 'application/json'],
  ['.sh', 'text/x-shellscript; charset=utf-8'],
  ['.ps1', 'text/plain; charset=utf-8'],
  ['.sha256', 'text/plain; charset=utf-8'],
  ['SHA256SUMS', 'text/plain; charset=utf-8'],
] as const;

export function contentType(name: string): string {
  return (
    mediaTypes.find(([suffix]) => name.endsWith(suffix))?.[1] ??
    'application/octet-stream'
  );
}

export function isCompanionFile(name: string): boolean {
  return /(?:\.sig|\.sha256|SHA256SUMS|\.release\.json)$/.test(name);
}

export function parseManifest<T>(
  schema: z.ZodType<T>,
  text: string,
  label: string
): T {
  try {
    return schema.parse(JSON.parse(text));
  } catch (error) {
    const detail = error instanceof Error ? error.message : String(error);
    throw new ManifestValidationError(`Invalid ${label}: ${detail}`, error);
  }
}

export function verifiedPair(
  files: LocalFiles,
  archive: LocalFile
): [LocalFile, LocalFile] {
  const checksumFile = files.get(`${archive.name}.sha256`);
  if (!checksumFile)
    throw new ManifestValidationError(`Missing checksum for ${archive.name}`);

  const expected = /^([a-f\d]{64})(?:[ \t]+\*?([^\r\n]+))?$/i.exec(
    checksumFile.text?.trim() ?? ''
  );
  if (
    !expected ||
    expected[1]?.toLowerCase() !== archive.sha256 ||
    (expected[2] && expected[2] !== archive.name)
  ) {
    throw new ChecksumMismatchError(archive.name);
  }
  return [archive, checksumFile];
}

export function manifestPointer(
  key: string,
  manifest: object
): PointerUploadOp {
  return {
    key,
    contentType: 'application/json',
    body: { text: `${JSON.stringify(manifest, null, 2)}\n` },
  };
}

export function skipPromotion(note?: string): Promotion {
  return { copies: [], pointerUploads: [], invalidationPaths: [], note };
}
