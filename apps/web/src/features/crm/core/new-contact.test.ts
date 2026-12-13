import { describe, expect, it } from 'vitest';
import {
  newContactDetails,
  newContactProblems,
  newContactVisibility,
} from './new-contact';

describe('newContactDetails', () => {
  it('sends only the details that were filled, as the server stores them', () => {
    expect(
      newContactDetails({
        role: '  Head   of Sales ',
        linkedin: ' https://www.linkedin.com/in/jane-roe ',
        phone: { country: 'US', value: '(202) 555-0143' },
      })
    ).toEqual({
      role: 'Head of Sales',
      linkedinUrl: 'https://www.linkedin.com/in/jane-roe',
      phones: ['+12025550143'],
    });
    expect(
      newContactDetails({
        role: ' ',
        linkedin: '',
        phone: { country: 'US', value: ' ' },
      })
    ).toEqual({});
  });

  it('refuses a number or profile the record would refuse', () => {
    const draft = { role: 'Owner', linkedin: '', phone: undefined };
    expect(
      newContactDetails({
        ...draft,
        phone: { country: 'US', value: '202 555' },
      })
    ).toBeUndefined();
    expect(
      newContactProblems({
        ...draft,
        phone: { country: 'US', value: '202 555' },
      })
    ).toEqual({ linkedin: false, phone: 'tooShort' });
    expect(
      newContactDetails({ ...draft, linkedin: 'example.com/in/jane' })
    ).toBeUndefined();
    expect(
      newContactProblems({ ...draft, linkedin: 'example.com/in/jane' })
    ).toEqual({ linkedin: true, phone: undefined });
  });

  it('leaves out a number while phone numbers are off', () => {
    expect(
      newContactDetails({ role: '', linkedin: '', phone: undefined })
    ).toEqual({});
  });
});

describe('newContactVisibility', () => {
  it('sends Just me only when it is the person’s own to choose', () => {
    const chosen = 'private' as const;
    expect(
      newContactVisibility({
        chosen,
        privateRecords: true,
        companyPrivate: false,
      })
    ).toBe('private');
    expect(
      newContactVisibility({
        chosen,
        privateRecords: false,
        companyPrivate: false,
      })
    ).toBe('team');
    expect(
      newContactVisibility({
        chosen,
        privateRecords: true,
        companyPrivate: true,
      })
    ).toBe('team');
  });
});
