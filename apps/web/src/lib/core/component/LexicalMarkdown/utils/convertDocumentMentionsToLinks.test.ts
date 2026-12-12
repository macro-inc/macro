// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';
import { convertDocumentMentionsToLinks } from './convertDocumentMentionsToLinks';

vi.mock('@core/util/platform', () => ({ isTauri: () => true }));

describe('convertDocumentMentionsToLinks in the desktop app', () => {
  it('links the mention to the web origin, not tauri://localhost', () => {
    const body = new DOMParser().parseFromString(
      '<span data-document-mention="true" data-document-id="doc-1" data-document-name="Plan" data-block-name="md">Plan</span>',
      'text/html'
    ).body;
    convertDocumentMentionsToLinks(body);
    expect(body.querySelector('a')?.getAttribute('href')).toBe(
      'https://macro.com/app/md/doc-1'
    );
  });
});
