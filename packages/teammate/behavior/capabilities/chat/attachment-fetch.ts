/**
 * Fetches a message's attachment from Macro as the agent, through the SDK:
 * the adapter behind `Chat.attachment`. Nothing is read past `downloadLimit`.
 */
import type { Macro } from '@macro-inc/sdk';
import type { Fetched } from './attachment.ts';
import type { Attachment } from './entry.ts';
import type { EmailLine } from './macro.ts';

/** The most bytes read of one attachment. */
export const downloadLimit = 20 * 1024 * 1024;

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

/** The body, or how big it is when that is over `limit`. */
export const readCapped = async (
  response: Response,
  limit = downloadLimit
): Promise<Uint8Array | { readonly tooLarge: number }> => {
  const declared = Number(response.headers.get('content-length') ?? Number.NaN);
  if (declared > limit) {
    await response.body?.cancel();
    return { tooLarge: declared };
  }
  const chunks: Uint8Array[] = [];
  let length = 0;
  const reader = response.body?.getReader();
  for (;;) {
    const read = await reader?.read();
    if (read === undefined || read.done) break;
    length += read.value.length;
    if (length > limit) {
      await reader?.cancel();
      return { tooLarge: length };
    }
    chunks.push(read.value);
  }
  return new Uint8Array(Buffer.concat(chunks));
};

/** Text that is really text: no NUL, and not mostly undecodable. */
const isText = (text: string): boolean =>
  !text.includes('\u0000') &&
  (text.match(/�/g)?.length ?? 0) <= text.length / 100;

export const fetchAttachment = async (
  macro: Macro,
  { type, id }: Attachment,
  email: (threadId: string) => Promise<readonly EmailLine[]>,
  get: (url: string) => Promise<Response> = (url) => fetch(url)
): Promise<Fetched> => {
  if (type === 'email_thread')
    return { kind: 'email', messages: await email(id) };
  if (type === 'static/image') {
    const response = await get(macro.images.byId(id).url);
    if (!response.ok)
      throw new Error(`the image could not be fetched (${response.status})`);
    const body = await readCapped(response);
    return body instanceof Uint8Array
      ? { kind: 'image', bytes: body }
      : { kind: 'too_large', bytes: body.tooLarge };
  }
  if (type !== 'document') return { kind: 'unsupported', type };

  const document = macro.documents.byId(id);
  const fileType = (await document.fileType())?.toLowerCase() ?? '';
  const name = (await document.name()) ?? undefined;
  const named = name === undefined ? {} : { name };
  if (binaryFileTypes.has(fileType))
    return { kind: 'unsupported', type: `${fileType} file` };
  if (imageFileTypes.has(fileType)) {
    const bytes = await document.bytes();
    return bytes.length > downloadLimit
      ? { kind: 'too_large', bytes: bytes.length }
      : { kind: 'image', bytes, ...named };
  }
  // Markdown for Macro's own documents, extracted text for PDF and Word, the
  // file itself for anything else.
  const text = await document.content();
  return isText(text)
    ? { kind: 'text', text, ...named }
    : { kind: 'unsupported', type: `${fileType || 'binary'} file` };
};
