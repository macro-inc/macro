/**
 * The links in a mail, as keys a guard can match without keeping the links:
 * a run woken by mail must not open the mail's own links (`agent/guards/
 * mail-wake.ts`). Pure.
 */
import { createHash } from 'node:crypto';

const links = /https?:\/\/[^\s<>"'`)\]}]+/gi;
const keyLength = 32;

/** A link without its query or fragment, hashed: enough to spot it again, and no token in it is kept. Undefined for a site's front page, which isn't a link from the mail. */
export const linkKey = (url: string): string | undefined => {
  if (!URL.canParse(url)) return undefined;
  const { protocol, host, pathname } = new URL(url);
  if (protocol !== 'http:' && protocol !== 'https:') return undefined;
  const path = pathname.replace(/\/+$/, '');
  if (path === '') return undefined;
  return createHash('sha256')
    .update(`${host.toLowerCase()}${path}`)
    .digest('hex')
    .slice(0, keyLength);
};

/** Every http(s) link written in a text. */
export const linksIn = (text: string): readonly string[] =>
  [...text.matchAll(links)].map(([url]) => url.replace(/[.,;:!?]+$/, ''));

/** The keys of every link in a text, each once. */
export const linkKeys = (text: string): readonly string[] => [
  ...new Set(
    linksIn(text).flatMap((url) => {
      const key = linkKey(url);
      return key === undefined ? [] : [key];
    })
  ),
];
