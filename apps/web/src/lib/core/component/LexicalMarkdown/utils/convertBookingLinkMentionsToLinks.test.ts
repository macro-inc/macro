// @vitest-environment jsdom

import { getWebOrigin } from '@core/util/webOrigin';
import { describe, expect, it } from 'vitest';
import { convertBookingLinkMentionsToLinks } from './convertBookingLinkMentionsToLinks';
import { convertDocumentMentionsToLinks } from './convertDocumentMentionsToLinks';

function convert(html: string) {
  const body = new DOMParser().parseFromString(html, 'text/html').body;
  convertBookingLinkMentionsToLinks(body);
  return { body, link: body.querySelector('a') };
}

describe('convertBookingLinkMentionsToLinks', () => {
  it('converts a booking link mention span to an anchor tag', () => {
    const { link } = convert(
      '<span data-booking-link-mention="true" data-booking-profile-id="abc123" data-booking-slug="30min" data-booking-label="30 Minute Meeting" data-booking-url="https://macro.com/app/book/abc123/30min">30 Minute Meeting</span>'
    );

    expect(link).not.toBeNull();
    expect(link?.href).toBe('https://macro.com/app/book/abc123/30min');
    expect(link?.textContent).toBe('30 Minute Meeting');
    expect(link?.getAttribute('data-booking-link-mention')).toBe('true');
    expect(link?.getAttribute('data-booking-profile-id')).toBe('abc123');
    expect(link?.getAttribute('data-booking-slug')).toBe('30min');
    expect(link?.getAttribute('data-booking-label')).toBe('30 Minute Meeting');
    expect(link?.getAttribute('data-booking-url')).toBe(
      'https://macro.com/app/book/abc123/30min'
    );
  });

  it('uses slug as fallback label when label is missing', () => {
    const { link } = convert(
      '<span data-booking-link-mention="true" data-booking-profile-id="abc123" data-booking-slug="quick-call" data-booking-url="https://macro.com/app/book/abc123/quick-call">quick-call</span>'
    );

    expect(link?.textContent).toBe('quick-call');
  });

  it('uses text content as fallback when label and slug are missing', () => {
    const { link } = convert(
      '<span data-booking-link-mention="true" data-booking-profile-id="abc123" data-booking-url="https://macro.com/app/book/abc123">Book a meeting</span>'
    );

    expect(link?.textContent).toBe('Book a meeting');
  });

  it('skips elements without a booking URL', () => {
    const { link } = convert(
      '<span data-booking-link-mention="true" data-booking-profile-id="abc123">Missing URL</span>'
    );

    expect(link).toBeNull();
  });

  it('does not add slug attribute when slug is empty', () => {
    const { link } = convert(
      '<span data-booking-link-mention="true" data-booking-profile-id="abc123" data-booking-slug="" data-booking-url="https://macro.com/app/book/abc123">Booking link</span>'
    );

    expect(link?.hasAttribute('data-booking-slug')).toBe(false);
  });
});

describe('convertDocumentMentionsToLinks', () => {
  function convert(html: string) {
    const body = new DOMParser().parseFromString(html, 'text/html').body;
    const mentions = convertDocumentMentionsToLinks(body);
    return { mentions, link: body.querySelector('a') };
  }

  const MENTION =
    '<span data-document-mention="true" data-document-id="doc-1" data-document-name="Plan" data-block-name="md"%s>Plan</span>';

  it('links the mention and preserves an explicit collapsed flag either way', () => {
    const expanded = convert(MENTION.replace('%s', ' data-collapsed="false"'));
    expect(expanded.mentions[0]?.collapsed).toBe(false);
    expect(expanded.link?.getAttribute('data-collapsed')).toBe('false');

    const collapsed = convert(MENTION.replace('%s', ' data-collapsed="true"'));
    expect(collapsed.mentions[0]?.collapsed).toBe(true);
    expect(collapsed.link?.getAttribute('data-collapsed')).toBe('true');
  });

  it('leaves the flag off when the mention never carried one', () => {
    const { mentions, link } = convert(MENTION.replace('%s', ''));
    expect(mentions[0]?.collapsed).toBeUndefined();
    expect(link?.hasAttribute('data-collapsed')).toBe(false);
    expect(link?.getAttribute('href')).toBe(`${getWebOrigin()}/app/md/doc-1`);
  });
});
