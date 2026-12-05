import { describe, expect, it, vi } from 'vitest';
import { canvasEditSummary } from './Canvas';

// The document chip pulls in the app's live clients; these tests need none.
vi.mock('@core/component/ItemPreview', () => ({ ItemPreview: () => null }));

describe('canvas tools', () => {
  it('words an edit’s result from the message catalog, by count', () => {
    expect(canvasEditSummary(1)).toBe('1 operation');
    expect(canvasEditSummary(4)).toBe('4 operations');
  });
});
