import { Result } from 'neverthrow';

/** A bare email domain: no local part, two or more labels. */
export const DOMAIN_PATTERN = /^[a-z0-9-]+(\.[a-z0-9-]+)+$/i;

const MAX_DOMAIN_LENGTH = 253;

const parseUrl = Result.fromThrowable((value: string) => new URL(value));

/**
 * The email domain someone meant by `text`, lowercased: a bare domain, an
 * address (`person@example.com`, `@example.com`), or a website
 * (`https://www.example.com/about`).
 * `undefined` when it names no domain.
 */
export function parseDomain(text: string): string | undefined {
  let candidate = text.trim().toLowerCase();
  const at = candidate.lastIndexOf('@');
  if (at >= 0) candidate = candidate.slice(at + 1);
  else if (candidate.includes('/') || candidate.startsWith('www.')) {
    const url = parseUrl(
      candidate.includes('://') ? candidate : `https://${candidate}`
    );
    if (url.isErr()) return undefined;
    candidate = url.value.hostname.replace(/^www\./, '');
  }
  candidate = candidate.replace(/\.$/, '');
  if (candidate.length > MAX_DOMAIN_LENGTH || !DOMAIN_PATTERN.test(candidate))
    return undefined;
  return candidate;
}

/** The longest email address SMTP carries. */
export const MAX_ADDRESS_LENGTH = 254;

const LOCAL_PART_PATTERN = /^[a-z0-9.!#$%&'*+/=?^_`{|}~-]+$/i;

/** What one typed or pasted entry names: a domain, an address, or a search. */
export type EmailTargetEntry =
  | { kind: 'empty' }
  | { kind: 'search'; query: string }
  | { kind: 'domain'; domain: string }
  | { kind: 'address'; address: string }
  | { kind: 'invalid_address' };

/**
 * Reads one entry the way a person types or pastes it: a bare domain, a
 * website (`https://www.example.com/pricing`), an address
 * (`ana@example.com`, a `mailto:` link, `Ana <ana@example.com>`), or
 * `@example.com` for the domain.
 * Text with no `@` that names no domain is a search; text with an `@` that
 * doesn't make a full address is invalid.
 */
export function parseEmailTarget(text: string): EmailTargetEntry {
  let value = text.trim();
  if (!value) return { kind: 'empty' };
  const bracketed = value.match(/<([^<>]*)>\s*$/);
  if (bracketed) value = bracketed[1].trim();
  value = value.replace(/^mailto:/i, '').replace(/[?#].*$/, '');
  if (!value.includes('@')) {
    const domain = /\s/.test(value) ? undefined : parseDomain(value);
    return domain
      ? { kind: 'domain', domain }
      : { kind: 'search', query: text.trim() };
  }
  if (value.startsWith('@')) {
    const domain = parseDomain(value);
    return domain ? { kind: 'domain', domain } : { kind: 'invalid_address' };
  }
  const at = value.lastIndexOf('@');
  const local = value.slice(0, at);
  const domain = parseDomain(value.slice(at + 1));
  const address = `${local}@${domain}`.toLowerCase();
  if (
    !domain ||
    !LOCAL_PART_PATTERN.test(local) ||
    local.startsWith('.') ||
    local.endsWith('.') ||
    local.includes('..') ||
    address.length > MAX_ADDRESS_LENGTH
  )
    return { kind: 'invalid_address' };
  return { kind: 'address', address };
}

/** A pasted list split into its entries: commas, semicolons or new lines. */
export function splitEmailTargets(text: string): string[] {
  const entries: string[] = [];
  let entry = '';
  let quoted = false;
  let bracketed = false;
  for (const char of text) {
    // A display name like "Lee, Ana" keeps its comma; a new line always ends
    // an entry, so one unbalanced quote can't swallow the rest of the list.
    if (char === '\n' || char === '\r') {
      quoted = false;
      bracketed = false;
    } else if (char === '"' && !bracketed) quoted = !quoted;
    else if (char === '“' && !bracketed) quoted = true;
    else if (char === '”' && !bracketed) quoted = false;
    else if (char === '<' && !quoted) bracketed = true;
    else if (char === '>' && !quoted) bracketed = false;
    if (
      char === '\n' ||
      char === '\r' ||
      ((char === ',' || char === ';') && !quoted && !bracketed)
    ) {
      entries.push(entry);
      entry = '';
    } else entry += char;
  }
  entries.push(entry);
  return entries.map((part) => part.trim()).filter(Boolean);
}
