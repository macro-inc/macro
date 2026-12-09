import { InvalidRequestError } from '../error-handler';
import { maskEmailHtml, unmaskEmailHtmlPart } from './email-html';
import { maskMarkdown, unmaskMarkdownPart } from './markdown';

/**
 * `markdown`: Macro Markdown (chat). `email-markdown`: Macro-authored or
 * plain-text email, which also keys `>` quotes and the `--` signature.
 * `email-html`: a sanitized email body.
 */
export type MaskFormat = 'markdown' | 'email-markdown' | 'email-html';

export type Unmasked = { content: string } | { failedParts: number[] };

function masker(format: MaskFormat, content: string, maxPartChars: number) {
  if (format === 'email-html') {
    const masked = maskEmailHtml(content, maxPartChars);
    return {
      parts: masked.parts,
      unmask: (sent: string, reply: string) =>
        unmaskEmailHtmlPart(sent, reply, masked),
      separator: '',
    };
  }
  const masked = maskMarkdown(
    content,
    maxPartChars,
    format === 'email-markdown'
  );
  return {
    parts: masked.parts,
    unmask: (sent: string, reply: string) =>
      unmaskMarkdownPart(sent, reply, masked.originals),
    separator: '\n\n',
  };
}

/** The parts a model may translate, with what it must not change keyed. */
export function mask(
  format: MaskFormat,
  content: string,
  maxPartChars: number
): string[] {
  return masker(format, content, maxPartChars).parts;
}

/**
 * Masks `content` again to rebuild its keys (nothing is stored between
 * calls), checks each reply against the part it answers and restores it.
 * Throws when the reply count does not match the part count.
 */
export function unmask(
  format: MaskFormat,
  content: string,
  replies: string[],
  maxPartChars: number
): Unmasked {
  const {
    parts,
    unmask: restore,
    separator,
  } = masker(format, content, maxPartChars);
  if (replies.length !== parts.length)
    throw new InvalidRequestError(
      `expected ${parts.length} parts, received ${replies.length}`
    );
  const restored = parts.map((sent, index) => restore(sent, replies[index]));
  const failedParts = restored.flatMap((part, index) =>
    part === null ? [index] : []
  );
  return failedParts.length
    ? { failedParts }
    : { content: restored.join(separator) };
}
