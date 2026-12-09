import { type LocalFiles, ManifestValidationError } from '../types.ts';

export const isCefArchive = (name: string) =>
  /^cef_binary_[a-zA-Z0-9._+-]+\.tar\.bz2$/.test(name);

export function cefPrefix(tag: string): string {
  if (!/^[a-zA-Z0-9][a-zA-Z0-9._-]*$/.test(tag)) {
    throw new ManifestValidationError(`Invalid CEF release tag: ${tag}`);
  }
  return `cef-codecs/${tag}/`;
}

export function cefFiles(files: LocalFiles) {
  const archives = [...files.values()].filter(({ name }) => isCefArchive(name));
  if (!archives.length)
    throw new ManifestValidationError('No CEF archives to publish');
  return archives;
}
