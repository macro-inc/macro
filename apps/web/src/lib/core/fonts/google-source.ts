/**
 * Google Fonts as the app loads them: the css2 stylesheet
 * (`fonts.googleapis.com`) and its WOFF2 files (`fonts.gstatic.com`).
 *
 * Both answer CORS requests and send `Cross-Origin-Resource-Policy:
 * cross-origin`, so they load under the app's
 * `Cross-Origin-Embedder-Policy: require-corp`; the app sets no
 * `Content-Security-Policy`. Answers are kept in Cache Storage, so a font
 * is fetched once per browser.
 */

/** Where an editor gets Google Fonts stylesheets and files. */
export interface GoogleFontSource {
  /** A stylesheet's text (Google's css2 API). */
  stylesheet: (url: string) => Promise<string>;
  /** A font file. */
  file: (url: string) => Promise<ArrayBuffer>;
}

/** The Cache Storage name; first used by the design editor, kept so its cache stays. */
const CACHE = 'fig-fonts-v1';

/** A response from Cache Storage, else the network (then cached). */
async function cachedFetch(url: string): Promise<Response> {
  let cache: Cache | undefined;
  try {
    cache = await caches.open(CACHE);
    const hit = await cache.match(url);
    if (hit) return hit;
  } catch {
    cache = undefined;
  }
  const response = await fetch(url, { mode: 'cors', credentials: 'omit' });
  if (!response.ok) throw new Error(`${url}: ${response.status}`);
  if (cache) {
    try {
      await cache.put(url, response.clone());
    } catch {
      // Storage full or unavailable: the font still loads this time.
    }
  }
  return response;
}

/** Google Fonts, fetched once per browser. */
export function createGoogleFontSource(): GoogleFontSource {
  return {
    stylesheet: async (url) => (await cachedFetch(url)).text(),
    file: async (url) => (await cachedFetch(url)).arrayBuffer(),
  };
}
