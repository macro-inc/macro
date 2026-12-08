/**
 * Fetches a message's attachment from Macro as the agent, through the SDK:
 * the adapter behind `Chat.attachment`. No file is read past `downloadLimit`;
 * text Macro extracted from a document (a PDF's, say) is read whole and cut
 * later. Every read has a deadline, and each way tried is a
 * `chat.attachment.fetch` span; when one way fails another is tried, and
 * when all do, the result says why and what was tried.
 */
import type { Macro } from '@macro-inc/sdk';
import { match } from 'ts-pattern';
import { passthrough, type Trace } from '../../agent/trace.ts';
import type { Fetched } from './attachment.ts';
import type { Attachment } from './entry.ts';
import type { EmailLine } from './macro.ts';

/** The most bytes read of one attachment. */
export const downloadLimit = 20 * 1024 * 1024;

/** How long one download may take, well under the script's own timeout. */
export const downloadTimeoutMs = 60_000;

/** A GET of a URL, stopped when `signal` aborts. */
export type Get = (url: string, signal: AbortSignal) => Promise<Response>;

/** File types read as images. */
const imageFileTypes = new Set([
  'png',
  'jpg',
  'jpeg',
  'gif',
  'webp',
  'avif',
  'tif',
  'tiff',
  'svg',
  'heic',
  'heif',
  'bmp',
]);

/** File types never read as text: media and archives. */
const binaryFileTypes = new Set([
  'mp4',
  'mov',
  'webm',
  'mkv',
  'avi',
  'm4v',
  'mp3',
  'wav',
  'm4a',
  'aac',
  'ogg',
  'flac',
  'zip',
  'gz',
  'tgz',
  'tar',
  '7z',
  'rar',
  'dmg',
  'iso',
  'exe',
  'bin',
]);

/** The body, or how big it is when that is over `limit`; throws once `signal` aborts. */
export const readCapped = async (
  response: Response,
  limit = downloadLimit,
  signal?: AbortSignal
): Promise<Uint8Array | { readonly tooLarge: number }> => {
  const declared = Number(response.headers.get('content-length') ?? Number.NaN);
  if (declared > limit) {
    await response.body?.cancel();
    return { tooLarge: declared };
  }
  const chunks: Uint8Array[] = [];
  let length = 0;
  const reader = response.body?.getReader();
  // A stalled body: cancelling ends the pending read, and the abort is thrown below.
  const stop = async () => {
    try {
      await reader?.cancel();
    } catch {
      // Already closed: the read ends anyway.
    }
  };
  signal?.addEventListener('abort', stop, { once: true });
  try {
    for (;;) {
      const read = await reader?.read();
      signal?.throwIfAborted();
      if (read === undefined || read.done) break;
      length += read.value.length;
      if (length > limit) {
        await reader?.cancel();
        return { tooLarge: length };
      }
      chunks.push(read.value);
    }
  } finally {
    signal?.removeEventListener('abort', stop);
  }
  return new Uint8Array(Buffer.concat(chunks));
};

/** Text that is really text: no NUL, and not mostly undecodable. */
const isText = (text: string): boolean =>
  !text.includes('\u0000') &&
  (text.match(/�/g)?.length ?? 0) <= text.length / 100;

/** A promise that rejects once `signal` aborts, with its reason. */
const aborted = (signal: AbortSignal): Promise<never> =>
  new Promise((_, reject) => {
    if (signal.aborted) reject(signal.reason);
    signal.addEventListener('abort', () => reject(signal.reason), {
      once: true,
    });
  });

/**
 * A capped download, given `timeoutMs` in all: its bytes, or how big it was.
 * `open` starts it, stopped when `signal` aborts. The deadline holds for all
 * of it, what `open` awaits before its request (the SDK's auth headers)
 * included, so nothing in a download outlives it.
 */
export const download = async (
  open: (signal: AbortSignal) => Promise<Response>,
  what: string,
  timeoutMs = downloadTimeoutMs
): Promise<Uint8Array | { readonly tooLarge: number }> => {
  const signal = AbortSignal.timeout(timeoutMs);
  try {
    const response = await Promise.race([open(signal), aborted(signal)]);
    if (!response.ok)
      throw new Error(`the ${what} could not be fetched (${response.status})`);
    return await readCapped(response, downloadLimit, signal);
  } catch (error) {
    if (signal.aborted)
      throw new Error(`the ${what} took over ${timeoutMs / 1000}s to download`);
    throw error;
  }
};

/** How long one SDK read (a file's record, its type, its text) may take. */
export const readTimeoutMs = 20_000;

/** `run`, given `timeoutMs`: its value, or an error saying it took too long. */
const bounded = async <Value>(
  what: string,
  run: (signal: AbortSignal) => Promise<Value>,
  timeoutMs = readTimeoutMs
): Promise<Value> => {
  const signal = AbortSignal.timeout(timeoutMs);
  try {
    return await Promise.race([run(signal), aborted(signal)]);
  } catch (error) {
    if (signal.aborted)
      throw new Error(`${what} took over ${timeoutMs / 1000}s`);
    throw error;
  }
};

/** Each way of reading an attachment, as its span names it. */
export type FetchPath =
  | 'images.download'
  | 'static_files.record'
  | 'documents.info'
  | 'documents.text'
  | 'documents.file'
  | 'email.thread';

/** How long an error's line may be in what was tried. */
const lineMax = 200;

/** An error as a short line for the agent: its message, never a stack. */
const errorLine = (error: unknown): string =>
  (error instanceof Error ? error.message : 'it failed').slice(0, lineMax);

/** One way of reading an attachment: its value, or the line saying how it failed. */
type Attempted<Value> =
  | { readonly ok: true; readonly value: Value }
  | { readonly ok: false; readonly line: string };

/**
 * Tries one way of reading an attachment, in its own `chat.attachment.fetch`
 * span (`chat.attachment.path`, and how it went), never throwing: a failure
 * comes back as `what` and why, for the agent to say what it tried.
 */
const attempt = <Value>(
  trace: Trace,
  path: FetchPath,
  what: string,
  run: () => Promise<Value>
): Promise<Attempted<Value>> =>
  trace(fetchSpan, async (span) => {
    span.set(fetchAttributes.path, path);
    try {
      const value = await run();
      span.set(fetchAttributes.outcome, 'ok');
      if (value instanceof Uint8Array)
        span.set(fetchAttributes.bytes, value.length);
      return { ok: true, value };
    } catch (error) {
      const line = errorLine(error);
      span.set(
        fetchAttributes.outcome,
        line.includes('took over') ? 'timed_out' : 'failed'
      );
      span.fail?.('attachment_fetch');
      return { ok: false, line: `${what}: ${line}` };
    }
  });

const fetchSpan = 'chat.attachment.fetch';
/** Which way, how it went, and how many bytes: never the attachment's id, name or content. */
const fetchAttributes = {
  path: 'chat.attachment.path',
  outcome: 'chat.attachment.fetch_outcome',
  bytes: 'chat.attachment.bytes',
} as const;

/** Every way failed: why, with what was tried. */
const unreachable = (reason: string, tried: readonly string[]): Fetched => ({
  kind: 'unreachable',
  reason,
  tried,
});

/** A capped download as what was fetched. */
const asImage = (
  bytes: Uint8Array | { readonly tooLarge: number },
  name?: string
): Fetched =>
  bytes instanceof Uint8Array
    ? { kind: 'image', bytes, ...(name === undefined ? {} : { name }) }
    : { kind: 'too_large', bytes: bytes.tooLarge };

/** A document's stored file, through its signed export URL, read up to the cap. */
const documentFile = async (
  macro: Macro,
  id: string,
  get: Get
): Promise<Uint8Array | { readonly tooLarge: number }> => {
  const { data, response } = await bounded('asking for the file', () =>
    macro._client.storage.exportDocument({ path: { document_id: id } })
  );
  if (data === undefined)
    throw new Error(
      `the file could not be fetched (${response?.status ?? 'no response'})`
    );
  // A signed URL carries its own authority: it is read as it is.
  return download((signal) => get(data.presigned_url, signal), 'file');
};

/** The text Macro extracted from a document (Markdown, PDF, Word), or undefined when it has none. */
const extractedText = async (
  macro: Macro,
  id: string
): Promise<string | undefined> => {
  const { data, response } = await bounded('reading its text', () =>
    macro._client.storage.getDocumentTextContent({
      path: { document_id: id },
    })
  );
  if (data === undefined)
    throw new Error(
      `the file could not be read (${response?.status ?? 'no response'})`
    );
  return data.text ?? undefined;
};

/** A document's file type and name. */
const documentInfo = (macro: Macro, id: string) =>
  bounded('reading what file it is', async () => {
    const handle = macro.documents.byId(id);
    const fileType = (await handle.fileType())?.toLowerCase() ?? '';
    const name = (await handle.name()) ?? undefined;
    return { fileType, name };
  });

/**
 * A file: its type first, then an image's stored file, or a text file's
 * text: Macro's extracted text, else the stored file itself, either way
 * tried when the other fails.
 */
const document = async (
  macro: Macro,
  id: string,
  get: Get,
  trace: Trace
): Promise<Fetched> => {
  const tried: string[] = [];
  const info = await attempt(
    trace,
    'documents.info',
    'read which file it is from Macro',
    () => documentInfo(macro, id)
  );
  if (!info.ok)
    return unreachable("the file's record could not be read from Macro", [
      info.line,
    ]);
  const { fileType, name } = info.value;
  const named = name === undefined ? {} : { name };
  if (binaryFileTypes.has(fileType))
    return { kind: 'unsupported', type: `${fileType} file` };
  const file = () =>
    attempt(trace, 'documents.file', "downloaded the stored file", () =>
      documentFile(macro, id, get)
    );
  if (imageFileTypes.has(fileType)) {
    const image = await file();
    return image.ok
      ? asImage(image.value, name)
      : unreachable('the image file could not be fetched from Macro', [
          image.line,
        ]);
  }
  const extracted = await attempt(
    trace,
    'documents.text',
    'read the text Macro extracted from it',
    () => extractedText(macro, id)
  );
  if (extracted.ok && extracted.value !== undefined)
    return { kind: 'text', text: extracted.value, ...named };
  if (!extracted.ok) tried.push(extracted.line);
  // No extracted text, or it couldn't be read: the stored file itself, when it is text.
  const stored = await file();
  if (!stored.ok)
    return unreachable('the file could not be read from Macro', [
      ...tried,
      stored.line,
    ]);
  if (!(stored.value instanceof Uint8Array))
    return { kind: 'too_large', bytes: stored.value.tooLarge };
  const text = new TextDecoder().decode(stored.value);
  return isText(text)
    ? { kind: 'text', text, ...named }
    : { kind: 'unsupported', type: `${fileType || 'binary'} file` };
};

/** A static file's record, as the static file service keeps it. */
type FileRecord = {
  readonly contentType: string;
  readonly uploaded: boolean;
};

const fileRecord = async (macro: Macro, id: string): Promise<FileRecord> => {
  const { data, response } = await bounded('reading its record', (signal) =>
    macro._client.staticFiles.handleGetMetadata({
      path: { file_id: id },
      signal,
    })
  );
  if (data === undefined)
    throw new Error(
      `the record could not be read (${response?.status ?? 'no response'})`
    );
  return { contentType: data.content_type, uploaded: data.is_uploaded };
};

/**
 * An image in Macro's file store: downloaded as the agent; when that fails,
 * its record says whether there is a file to read at all, and if there is,
 * it is downloaded once more. Each way tried is said when all fail.
 */
const staticImage = async (
  macro: Macro,
  id: string,
  trace: Trace
): Promise<Fetched> => {
  // Read as the agent: from a script, static files are behind the
  // agent's relay, which refuses a request without its key.
  const image = macro.images.byId(id);
  const fetchImage = () =>
    download((signal) => macro.images.download(image, { signal }), 'image');
  const first = await attempt(
    trace,
    'images.download',
    "downloaded it from Macro's file store",
    fetchImage
  );
  if (first.ok) return asImage(first.value);
  const tried = [first.line];
  const record = await attempt(
    trace,
    'static_files.record',
    "read its record from Macro's file store",
    () => fileRecord(macro, id)
  );
  if (!record.ok)
    return unreachable('the image could not be fetched from Macro', [
      ...tried,
      record.line,
    ]);
  const { contentType, uploaded } = record.value;
  tried.push(
    `read its record from Macro's file store: ${contentType.slice(0, 60)}, ${uploaded ? 'uploaded' : 'never finished uploading'}`
  );
  if (!uploaded)
    return unreachable(
      "the image's upload never finished, so Macro has no file to show",
      tried
    );
  const again = await attempt(
    trace,
    'images.download',
    'downloaded it again',
    fetchImage
  );
  if (again.ok) return asImage(again.value);
  return unreachable('the image could not be fetched from Macro', [
    ...tried,
    again.line,
  ]);
};

/**
 * What a message's attachment holds, read as the agent. Never throws: when
 * every way of reading it fails, it is `unreachable`, with why and each way
 * tried, so the agent can say what it tried and try something else.
 */
export const fetchAttachment = async (
  macro: Macro,
  { type, id }: Attachment,
  email: (threadId: string) => Promise<readonly EmailLine[]>,
  get: Get = (url, signal) => fetch(url, { signal }),
  trace: Trace = passthrough
): Promise<Fetched> =>
  match(type)
    .with('email_thread', async (): Promise<Fetched> => {
      const thread = await attempt(
        trace,
        'email.thread',
        'read the email thread from Macro',
        () => bounded('reading the thread', () => email(id))
      );
      return thread.ok
        ? { kind: 'email', messages: thread.value }
        : unreachable('the email thread could not be read from Macro', [
            thread.line,
          ]);
    })
    .with('static/image', () => staticImage(macro, id, trace))
    .with('document', () => document(macro, id, get, trace))
    .otherwise(async (): Promise<Fetched> => ({ kind: 'unsupported', type }));
