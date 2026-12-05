import { describe, expect, it, vi } from 'vitest';
import { readDesignHandler } from './Design';

// The document chip pulls in the app's live clients; these tests need none.
vi.mock('@core/component/ItemPreview', () => ({ ItemPreview: () => null }));

describe('design tools', () => {
  it('reads designs without a response hook', () => {
    expect(readDesignHandler.handleResponse).toBeUndefined();
  });
});
