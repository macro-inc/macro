import { createRoot } from 'solid-js';
import { createStore } from 'solid-js/store';
import { describe, expect, it, vi } from 'vitest';

vi.mock('../queries/runtime', () => ({
  fetchArtifactCredential: vi.fn(),
  grantArtifactConsent: vi.fn(),
}));
vi.mock('../queries/own-apps', () => ({ writeOwnAppAsPerson: vi.fn() }));
vi.mock('../components/app-dialogs', () => ({
  confirmAppWrite: vi.fn(),
  connectAppForPage: vi.fn(),
}));

const { createArtifactRuntime } = await import('./create-artifact-runtime');

describe('createArtifactRuntime', () => {
  it('sends the page messages postMessage can clone, from store-backed query data', async () => {
    const relayed: unknown[] = [];
    // Query results are store proxies, which structured cloning refuses.
    const [declares] = createStore({ apps: ['stripe', 'linear'] });

    await createRoot(async (dispose) => {
      createArtifactRuntime({
        documentId: () => '0190f5a0-0000-7000-8000-000000000001',
        host: () => 'page',
        visitor: () => true,
        props: () => ({}),
        ownDatabaseId: () => undefined,
        apps: () => declares.apps,
        runtime: () => '2',
        token: () => undefined,
        relay: (message) => relayed.push(structuredClone(message)),
      });
      await Promise.resolve();
      dispose();
    });

    expect(relayed).toContainEqual(
      expect.objectContaining({
        type: 'macro:init',
        apps: ['stripe', 'linear'],
      })
    );
  });
});
