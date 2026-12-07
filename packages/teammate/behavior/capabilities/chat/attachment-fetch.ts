/**
 * Fetches a message's attachment from Macro as the agent, through the SDK:
 * the adapter behind `Chat.attachment`. No file is read past `downloadLimit`;
 * text Macro extracted from a document (a PDF's, say) is read whole and cut later.
 */
import type { Macro } from '@macro-inc/sdk';
import { match } from 'ts-pattern';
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

/** A capped download, given `timeoutMs` in all: its bytes, or how big it was. `open` starts it, stopped when `signal` aborts. */
export const download = async (
  open: (signal: AbortSignal) => Promise<Response>,
  what: string,
  timeoutMs = downloadTimeoutMs
): Promise<Uint8Array | { readonly tooLarge: number }> => {
  const signal = AbortSignal.timeout(timeoutMs);
  try {
    const response = await open(signal);
    if (!response.ok)
      throw new Error(`the ${what} could not be fetched (${response.status})`);
    return await readCapped(response, downloadLimit, signal);
  } catch (error) {
    if (signal.aborted)
      throw new Error(`the ${what} took over ${timeoutMs / 1000}s to download`);
    throw error;
  }
};

/** A document's stored file, through its signed export URL, read up to the cap. */
const documentFile = async (
  macro: Macro,
  id: string,
  get: Get
): Promise<Uint8Array | { readonly tooLarge: number }> => {
  const { data, response } = await macro._client.storage.exportDocument({
    path: { document_id: id },
  });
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
  const { data, response } = await macro._client.storage.getDocumentTextContent(
    { path: { document_id: id } }
  );
  if (data === undefined)
    throw new Error(
      `the file could not be read (${response?.status ?? 'no response'})`
    );
  return data.text ?? undefined;
};

const document = async (
  macro: Macro,
  id: string,
  get: Get
): Promise<Fetched> => {
  const handle = macro.documents.byId(id);
  const fileType = (await handle.fileType())?.toLowerCase() ?? '';
  const name = (await handle.name()) ?? undefined;
  const named = name === undefined ? {} : { name };
  if (binaryFileTypes.has(fileType))
    return { kind: 'unsupported', type: `${fileType} file` };
  if (imageFileTypes.has(fileType)) {
    const bytes = await documentFile(macro, id, get);
    return bytes instanceof Uint8Array
      ? { kind: 'image', bytes, ...named }
      : { kind: 'too_large', bytes: bytes.tooLarge };
  }
  const extracted = await extractedText(macro, id);
  if (extracted !== undefined)
    return { kind: 'text', text: extracted, ...named };
  // No extracted text: the stored file itself, when it is text.
  const bytes = await documentFile(macro, id, get);
  if (!(bytes instanceof Uint8Array))
    return { kind: 'too_large', bytes: bytes.tooLarge };
  const text = new TextDecoder().decode(bytes);
  return isText(text)
    ? { kind: 'text', text, ...named }
    : { kind: 'unsupported', type: `${fileType || 'binary'} file` };
};

export const fetchAttachment = (
  macro: Macro,
  { type, id }: Attachment,
  email: (threadId: string) => Promise<readonly EmailLine[]>,
  get: Get = (url, signal) => fetch(url, { signal })
): Promise<Fetched> =>
  match(type)
    .with(
      'email_thread',
      async (): Promise<Fetched> => ({
        kind: 'email',
        messages: await email(id),
      })
    )
    .with('static/image', async (): Promise<Fetched> => {
      // Read as the agent: from a script, static files are behind the
      // agent's relay, which refuses a request without its key.
      const image = macro.images.byId(id);
      const bytes = await download(
        (signal) => macro.images.download(image, { signal }),
        'image'
      );
      return bytes instanceof Uint8Array
        ? { kind: 'image', bytes }
        : { kind: 'too_large', bytes: bytes.tooLarge };
    })
    .with('document', () => document(macro, id, get))
    .otherwise(async (): Promise<Fetched> => ({ kind: 'unsupported', type }));
