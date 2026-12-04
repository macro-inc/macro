/**
 * The files a step touches for a sandboxed script, opened by the agent's
 * process only where the script may reach itself (`Places`). A path's text
 * proves nothing: a script can put a link under its own directory that
 * points anywhere. So each file is opened first, never through a link at its
 * end, and then where it really is, as the kernel opened it, is checked: no
 * link swapped in between the check and the use can move it.
 */
import { constants } from 'node:fs';
import {
  type FileHandle,
  mkdir,
  open,
  readlink,
  realpath,
} from 'node:fs/promises';
import { basename, dirname } from 'node:path';
import { within } from './browse.ts';

/** The roots as they really are; one that doesn't exist holds nothing. */
const realRoots = async (roots: readonly string[]): Promise<string[]> =>
  (
    await Promise.all(roots.map((root) => realpath(root).catch(() => '')))
  ).filter((root) => root !== '');

/** Opens `path`, never through a link at its end, and checks where it really is. */
const openWithin = async (
  path: string,
  roots: readonly string[],
  flags: number
): Promise<FileHandle> => {
  // Non-blocking, so a pipe put there can't hold the session's queue open.
  const handle = await open(
    path,
    flags | constants.O_NOFOLLOW | constants.O_NONBLOCK,
    0o644
  ).catch((error: unknown) => {
    throw new Error(
      `${path} can't be opened (a link isn't followed): ${error instanceof Error ? error.message : String(error)}`
    );
  });
  const refuse = async (why: string): Promise<never> => {
    await handle.close();
    throw new Error(why);
  };
  const stat = await handle.stat();
  if (!stat.isFile()) return refuse(`${path} isn't a file`);
  // A hard link names a file that lives elsewhere too, as much as a symbolic one.
  if (stat.nlink > 1)
    return refuse(`${path} is a hard link: copy the file there instead`);
  // Linux names every open file under /proc, links resolved.
  const really = await readlink(`/proc/self/fd/${handle.fd}`);
  if (within(really, await realRoots(roots))) return handle;
  return refuse(`${path} is really ${really}, outside ${roots.join(' and ')}`);
};

/** The largest file Playwright sends as bytes rather than by path. */
export const mostUploadBytes = 50 * 1024 * 1024;

/** A file to upload, read where it really is, inside `roots`. */
export const readWithin = async (
  path: string,
  roots: readonly string[]
): Promise<{ name: string; mimeType: string; buffer: Buffer }> => {
  const handle = await openWithin(path, roots, constants.O_RDONLY);
  try {
    if ((await handle.stat()).size > mostUploadBytes)
      throw new Error(
        `${path} is over ${mostUploadBytes / 1024 / 1024} MB, the most a script's upload can send`
      );
    return {
      name: basename(path),
      mimeType: Bun.file(path).type,
      buffer: await handle.readFile(),
    };
  } finally {
    await handle.close();
  }
};

/** Where the nearest directory of `path` that exists really is. */
const nearestExisting = async (path: string): Promise<string> => {
  const real = await realpath(path).catch(() => undefined);
  if (real !== undefined) return real;
  const parent = dirname(path);
  return parent === path ? path : nearestExisting(parent);
};

/** Writes `bytes` to `path`, only once it is known to be inside `roots`. */
export const writeWithin = async (
  path: string,
  roots: readonly string[],
  bytes: Uint8Array
): Promise<void> => {
  // Nothing is made through a link that leads out: not a directory, not the file.
  const real = await realRoots(roots);
  const existing = await nearestExisting(dirname(path));
  if (!within(existing, real))
    throw new Error(
      `${path} is really under ${existing}, outside ${roots.join(' and ')}`
    );
  await mkdir(dirname(path), { recursive: true });
  // Truncated only after the check, so a file outside is never emptied.
  const handle = await openWithin(
    path,
    roots,
    constants.O_WRONLY | constants.O_CREAT
  );
  try {
    await handle.truncate(0);
    await handle.write(bytes, 0, bytes.length, 0);
  } finally {
    await handle.close();
  }
};
