import { describe, expect, it } from 'vitest';
import { inlineContentIds, isShownInline } from './inline-images';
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
