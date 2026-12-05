import { describe, expect, it, vi } from 'vitest';
import {
  readIllustratorDocumentHandler,
  readPhotoshopDocumentHandler,
} from './DesignDocument';

// The document chip pulls in the app's live clients; these tests need none.
vi.mock('@core/component/ItemPreview', () => ({ ItemPreview: () => null }));

describe('Photoshop and Illustrator document tools', () => {
  it('reads documents without a response hook', () => {
    expect(readPhotoshopDocumentHandler.handleResponse).toBeUndefined();
    expect(readIllustratorDocumentHandler.handleResponse).toBeUndefined();
  });
});
