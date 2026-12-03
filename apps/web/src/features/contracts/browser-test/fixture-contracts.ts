import { contentHash, toHex } from '@core/util/hash';
import { v7 as uuidv7 } from 'uuid';
import { createBrowserChangeFeed } from '../queries/change-feed';
import { createIndexedDbDocumentBlobs } from '../queries/document-blobs';
import { createBrowserExclusive } from '../queries/exclusive';
import { buildExecutedPdf } from '../queries/executed-pdf';
import {
  createLocalContracts,
  localContractsStorageKey,
} from '../queries/local-contracts';
import { openPdfDocument } from '../queries/pdf-document';

export const FIXTURE_DOCUMENT_STORE = 'macro-contracts-fixture-documents';
/** The account the fixture is signed in as. */
export const FIXTURE_STORAGE_KEY = localContractsStorageKey('fixture-viewer');

/**
 * The real browser-local adapter, pointed at the fixture's own signing page
 * and document store. `?now=` pins the clock so statuses are reproducible.
 */
export function createFixtureContracts() {
  const pinned = new URLSearchParams(location.search).get('now');
  return createLocalContracts({
    storage: window.localStorage,
    storageKey: FIXTURE_STORAGE_KEY,
    blobs: createIndexedDbDocumentBlobs(FIXTURE_DOCUMENT_STORE),
    changes: createBrowserChangeFeed(
      'macro-contracts-fixture',
      FIXTURE_STORAGE_KEY
    ),
    exclusive: createBrowserExclusive(FIXTURE_STORAGE_KEY),
    openPdf: openPdfDocument,
    buildExecutedPdf,
    digestText: (text) => contentHash(new TextEncoder().encode(text)),
    digestBytes: contentHash,
    clock: () => pinned ?? new Date().toISOString(),
    newId: uuidv7,
    newToken: () => toHex(crypto.getRandomValues(new Uint8Array(32))),
    // The pinned clock travels with the link, so both pages agree on the
    // time. The secret is the fragment, as in a real link.
    signingUrl: (token) =>
      `${location.origin}/src/features/contracts/browser-test/signing.html${pinned ? `?now=${encodeURIComponent(pinned)}` : ''}#${token}`,
  });
}

/** Apply the app's theme tokens; `?theme=light` picks the light theme. */
export async function applyFixtureTheme() {
  const light = new URLSearchParams(location.search).get('theme') === 'light';
  const [{ themeCssVars }, { macroDarkTheme }, { macroLightTheme }] =
    await Promise.all([
      import('../../theme/utils/themeCssVars'),
      import('../../theme/themes/macro-dark'),
      import('../../theme/themes/macro-light'),
    ]);
  document.documentElement.dataset.themeLight = String(light);
  const tokens = themeCssVars(light ? macroLightTheme : macroDarkTheme);
  for (const [key, token] of Object.entries(tokens)) {
    document.documentElement.style.setProperty(key, token);
  }
}
