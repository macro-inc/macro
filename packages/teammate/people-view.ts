/**
 * The owner's view of who the agent knows, read on its computer: what the
 * People pane shows (`behavior/capabilities/people/view.ts`, and DESIGN.md
 * there, "The owner's view"). The image's `macro-agent-people` runs it from
 * the selected runtime, as `macro` but outside the agent's sandbox, for
 * Macro's harness:
 *
 *     bun people-view.ts <people directory>   < one JSON request line
 *
 * The request is `{"v":1,"op":"list","now":"<instant>"}` or
 * `{"v":1,"op":"card","key":"<16 hex>","now":"<instant>"}`. It prints one
 * JSON line, the answer, and exits 0; a request it can't read exits 2
 * without an answer.
 *
 * It runs outside the sandbox, so it trusts nothing in the directory: each
 * entry is opened without following a link, and only a regular file under
 * the size cap is read. The agent could swap the directory, or a directory
 * on its path, for a link while it is read, so each opened file must be
 * where the kernel says it opened it (`/proc/self/fd`, on the computers'
 * Linux), and the directory must be the same one (device and inode) before
 * and after the read; a list read across a swap is empty, every entry
 * counted unreadable. A record that is skipped or doesn't parse is
 * counted, never echoed. It builds no Macro client and reads no
 * credentials: it imports nothing of the agent's context.
 */
// Bun before 1.4.2 has no Temporal: drop the polyfill once the repo's Bun has it.
import 'temporal-polyfill/global';
import { constants, type Stats } from 'node:fs';
import { lstat, open, readdir, readlink, realpath } from 'node:fs/promises';
import { join } from 'node:path';
import { z } from 'zod';
import { Person } from './behavior/capabilities/people/store.ts';
import {
  type PersonRow,
  type PersonView,
  personKey,
  rows,
  view,
} from './behavior/capabilities/people/view.ts';

/** A record larger than this is skipped: the agent writes far smaller ones. */
export const maxRecordBytes = 256 * 1024;
/** Directory entries read at most; past this they count as unreadable. */
export const maxRecords = 2000;
const maxRequestBytes = 4096;
const extension = '.json';
const badRequest = 2;

const Instant = z.string().refine((text) => {
  try {
    Temporal.Instant.from(text);
    return true;
  } catch {
    return false;
  }
});

export const Request = z.discriminatedUnion('op', [
  z.object({ v: z.literal(1), op: z.literal('list'), now: Instant }),
  z.object({
    v: z.literal(1),
    op: z.literal('card'),
    key: z.string().regex(/^[0-9a-f]{16}$/),
    now: Instant,
  }),
]);
export type Request = z.infer<typeof Request>;

type Timings = {
  readonly readMs: number;
  readonly computeMs: number;
  readonly records: number;
  readonly unreadable: number;
};

export type Answer =
  | {
      readonly v: 1;
      readonly state: 'ready';
      readonly asOf: string;
      readonly people: readonly PersonRow[];
      readonly unreadable: number;
      readonly timings: Timings;
    }
  | {
      readonly v: 1;
      readonly state: 'ready';
      readonly asOf: string;
      readonly person: PersonView | null;
      readonly timings: Timings;
    };

/**
 * Whether the system says where an open file is (Linux's `/proc/self/fd`,
 * as on every computer). Elsewhere (a developer's Mac) only the directory's
 * before-and-after check guards the read.
 */
const opensAreVisible = async (): Promise<boolean> => {
  try {
    return (await lstat('/proc/self/fd')).isDirectory();
  } catch {
    return false;
  }
};

/**
 * One entry's record, or undefined when it is skipped or doesn't parse,
 * including a file that is not at `path` once opened: one reached through a
 * directory swapped for a link.
 */
export const readRecord = async (path: string): Promise<Person | undefined> => {
  try {
    const file = await open(
      path,
      constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK
    );
    try {
      if (
        (await opensAreVisible()) &&
        (await readlink(`/proc/self/fd/${file.fd}`)) !== path
      )
        return undefined;
      const info = await file.stat();
      if (!info.isFile() || info.size > maxRecordBytes) return undefined;
      const buffer = Buffer.alloc(maxRecordBytes + 1);
      const { bytesRead } = await file.read(buffer, 0, buffer.length, 0);
      if (bytesRead > maxRecordBytes) return undefined;
      const parsed = Person.safeParse(
        JSON.parse(buffer.subarray(0, bytesRead).toString('utf8'))
      );
      return parsed.success ? parsed.data : undefined;
    } finally {
      await file.close();
    }
  } catch {
    return undefined;
  }
};

const missing = (error: unknown): boolean =>
  error instanceof Error && 'code' in error && error.code === 'ENOENT';

/** The records in the directory, and how many entries were skipped or didn't parse. */
export const readPeople = async (
  directory: string
): Promise<{
  readonly people: readonly Person[];
  readonly unreadable: number;
}> => {
  let names: readonly string[];
  let before: Stats;
  try {
    // The directory itself must be where it says: no link anywhere on its path.
    before = await lstat(directory);
    if (!before.isDirectory() || (await realpath(directory)) !== directory)
      return { people: [], unreadable: 1 };
    names = (await readdir(directory))
      .filter((name) => name.endsWith(extension))
      .sort();
  } catch (error) {
    if (missing(error)) return { people: [], unreadable: 0 };
    throw error;
  }
  const people: Person[] = [];
  let unreadable = Math.max(0, names.length - maxRecords);
  for (const name of names.slice(0, maxRecords)) {
    const person = await readRecord(join(directory, name));
    if (person === undefined) unreadable += 1;
    else people.push(person);
  }
  // Read across a swap of the directory: none of it counts.
  if (!sameDirectory(before, await statOf(directory)))
    return { people: [], unreadable: Math.max(names.length, 1) };
  return { people, unreadable };
};

const statOf = async (path: string): Promise<Stats | undefined> => {
  try {
    return await lstat(path);
  } catch {
    return undefined;
  }
};

const sameDirectory = (before: Stats, after: Stats | undefined): boolean =>
  after !== undefined &&
  after.isDirectory() &&
  after.dev === before.dev &&
  after.ino === before.ino;

/** The answer to a request, from the records in the directory. */
export const answer = async (
  request: Request,
  directory: string
): Promise<Answer> => {
  const started = performance.now();
  const { people, unreadable } = await readPeople(directory);
  const read = performance.now();
  const now = Temporal.Instant.from(request.now);
  const timings = (computed: number): Timings => ({
    readMs: Math.round(read - started),
    computeMs: Math.round(computed - read),
    records: people.length,
    unreadable,
  });
  if (request.op === 'list') {
    const listed = rows(people, now);
    return {
      v: 1,
      state: 'ready',
      asOf: request.now,
      people: listed,
      unreadable,
      timings: timings(performance.now()),
    };
  }
  const person = people.find(({ id }) => personKey(id) === request.key);
  const shown = person === undefined ? null : view(person, now);
  return {
    v: 1,
    state: 'ready',
    asOf: request.now,
    person: shown,
    timings: timings(performance.now()),
  };
};

/** The first line of stdin, or undefined past the size cap. */
const requestLine = async (): Promise<string | undefined> => {
  const chunks: Buffer[] = [];
  let size = 0;
  for await (const chunk of process.stdin) {
    const bytes = Buffer.from(chunk);
    size += bytes.length;
    if (size > maxRequestBytes) return undefined;
    chunks.push(bytes);
    if (bytes.includes(0x0a)) break;
  }
  return Buffer.concat(chunks).toString('utf8').split('\n')[0];
};

const parseRequest = (line: string | undefined): Request | undefined => {
  if (line === undefined) return undefined;
  try {
    const parsed = Request.safeParse(JSON.parse(line));
    return parsed.success ? parsed.data : undefined;
  } catch {
    return undefined;
  }
};

if (import.meta.main) {
  const directory = process.argv[2];
  const request = parseRequest(await requestLine());
  if (directory === undefined || directory === '' || request === undefined) {
    process.stderr.write('people-view: bad request\n');
    process.exit(badRequest);
  }
  process.stdout.write(`${JSON.stringify(await answer(request, directory))}\n`);
}
