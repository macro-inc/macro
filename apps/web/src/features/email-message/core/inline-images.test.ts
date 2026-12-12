import { describe, expect, it } from 'vitest';
import {
  attachmentForCidSource,
  inlineContentIds,
  isShownInline,
} from './inline-images';
import CASES from './inline-images-cases.json';

/**
 * The thread's rule over the cases the email service's copy
 * (`email_utils::inline_images`) is tested against, so a stored attachment
 * leaves the Files list exactly when the thread leaves it out.
 */
describe('isShownInline', () => {
  it.each(CASES)('$case', ({ html, contentId, shownInline }) => {
    expect(isShownInline(contentId, inlineContentIds(html ?? ''))).toBe(
      shownInline
    );
  });
});

describe('attachmentForCidSource', () => {
  const attachments = [
    { db_id: 'logo', content_id: '<logo@sender>' },
    { db_id: 'photo', content_id: 'photo@sender' },
    { db_id: 'file', content_id: null },
  ];
  it('finds the attachment by Content-ID, with or without angle brackets', () => {
    expect(attachmentForCidSource('cid:logo@sender', attachments)?.db_id).toBe(
      'logo'
    );
    expect(
      attachmentForCidSource('cid:<photo@sender>', attachments)?.db_id
    ).toBe('photo');
  });
  it('finds nothing for another source, an unknown or an empty Content-ID', () => {
    expect(
      attachmentForCidSource('https://example.com/logo@sender', attachments)
    ).toBeUndefined();
    expect(
      attachmentForCidSource('cid:other@sender', attachments)
    ).toBeUndefined();
    expect(attachmentForCidSource('cid:', attachments)).toBeUndefined();
    expect(
      attachmentForCidSource('cid:logo@sender', undefined)
    ).toBeUndefined();
  });
});
