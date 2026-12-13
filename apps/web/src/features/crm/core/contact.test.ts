import { describe, expect, it } from 'vitest';
import {
  contactCardDestinations,
  contactCompanyName,
  contactCompanySummary,
  contactEmails,
  contactRoleText,
  contactRowDetail,
  LINKEDIN_URL_MAX_CHARS,
  linkedinProfileUrl,
  orderPrimaryFirst,
  pasteWithinLimit,
  teamEmailRecipients,
} from './contact';

describe('contactCompanySummary', () => {
  const company = { id: 'company-1', name: 'Acme', hidden: false };

  it('returns the summary of the current company', () => {
    expect(contactCompanySummary({ companyId: 'company-1', company })).toBe(
      company
    );
  });

  it('asks for a read when the response has no summary', () => {
    expect(contactCompanySummary({ companyId: 'company-1' })).toBeUndefined();
    expect(
      contactCompanySummary({ companyId: 'company-1', company: null })
    ).toBeUndefined();
    expect(contactCompanySummary(undefined)).toBeUndefined();
  });

  it('drops a summary of a company the contact has left', () => {
    expect(
      contactCompanySummary({ companyId: 'company-2', company })
    ).toBeUndefined();
    expect(contactCompanySummary({ companyId: null, company })).toBeUndefined();
  });
});

describe('contactCompanyName', () => {
  it('names an unnamed company by its domain, as the company read does', () => {
    expect(
      contactCompanyName({
        id: 'company-1',
        name: 'Acme',
        domain: 'acme.com',
        hidden: false,
      })
    ).toBe('Acme');
    expect(
      contactCompanyName({
        id: 'company-1',
        name: null,
        domain: 'acme.com',
        hidden: false,
      })
    ).toBe('acme.com');
    expect(contactCompanyName({ id: 'company-1', hidden: false })).toBe('');
  });
});

describe('teamEmailRecipients', () => {
  it('addresses each person once and skips people without an address', () => {
    expect(
      teamEmailRecipients([
        { email: 'imani@northwind.example' },
        { email: ' ' },
        { email: null },
        {},
        { email: ' imani@northwind.example ' },
        { email: 'theo@northwind.example' },
      ])
    ).toEqual(['imani@northwind.example', 'theo@northwind.example']);
  });
});

describe('contactCardDestinations', () => {
  const contact = {
    id: 'person',
    linkedinUrl: 'https://www.linkedin.com/in/example-person',
    phones: [{ phone: '+12025550143', formatted: '+1 202-555-0143' }],
  };
  it('hides every destination when CRM access is revoked despite loaded contact data', () => {
    expect(contactCardDestinations(contact, true)).toEqual([
      { kind: 'contact', id: 'person' },
      { kind: 'linkedin', url: contact.linkedinUrl },
      {
        kind: 'phone',
        phone: '+12025550143',
        url: 'tel:+12025550143',
        formatted: '+1 202-555-0143',
      },
    ]);
    expect(contactCardDestinations(contact, false)).toEqual([]);
    expect(contactCardDestinations(undefined, true)).toEqual([]);
  });
  it('supports an older server with no phone field', () => {
    expect(contactCardDestinations({ id: 'person' }, true)).toEqual([
      { kind: 'contact', id: 'person' },
    ]);
  });
});

describe('orderPrimaryFirst', () => {
  it('moves the primary value to the front while preserving the rest', () => {
    expect(
      orderPrimaryFirst(
        ['second@example.com', 'first@example.com', 'third@example.com'],
        'first@example.com'
      )
    ).toEqual(['first@example.com', 'second@example.com', 'third@example.com']);
  });

  it('returns the same array when primary is already first or absent', () => {
    const ordered = ['first@example.com', 'second@example.com'];
    expect(orderPrimaryFirst(ordered, 'first@example.com')).toBe(ordered);
    expect(orderPrimaryFirst(ordered, null)).toBe(ordered);
    expect(orderPrimaryFirst(ordered, 'missing@example.com')).toBe(ordered);
  });
});

describe('contactEmails', () => {
  it('lists the primary address first even when emails arrive in another order', () => {
    expect(
      contactEmails({
        email: 'primary@example.com',
        emails: ['other@example.com', 'primary@example.com'],
      })
    ).toEqual(['primary@example.com', 'other@example.com']);
  });
});

describe('contact roles', () => {
  it('stores a role trimmed, with line breaks and repeated spaces made one space', () => {
    expect(contactRoleText('  Owner\n &   CEO \t')).toBe('Owner & CEO');
    expect(contactRoleText(' \n\t ')).toBe('');
  });

  it('pastes over the selection and keeps only what fits under the limit', () => {
    expect(
      pasteWithinLimit('Head of ', { start: 8, end: 8 }, 'Sales', 20)
    ).toEqual({ value: 'Head of Sales', caret: 13, cut: false });
    expect(
      pasteWithinLimit('Head of X', { start: 8, end: 9 }, 'Sales\nOps', 20)
    ).toEqual({ value: 'Head of Sales Ops', caret: 17, cut: false });
    expect(
      pasteWithinLimit('Owner', { start: 0, end: 0 }, 'Founder and ', 10)
    ).toEqual({ value: 'FoundOwner', caret: 5, cut: true });
  });

  it('never splits an emoji at the limit', () => {
    expect(
      pasteWithinLimit('', { start: 0, end: 0 }, 'ab\u{1F600}', 3)
    ).toEqual({ value: 'ab', caret: 2, cut: true });
  });
});

describe('linkedinProfileUrl', () => {
  // The same cases as contact_linkedin/test.rs in the CRM core crate.
  it('reads profile links as the server stores them', () => {
    for (const [typed, stored] of [
      ['linkedin.com/in/ada', 'https://www.linkedin.com/in/ada'],
      ['https://www.linkedin.com/in/ada/', 'https://www.linkedin.com/in/ada'],
      ['http://LinkedIn.com/in/ada', 'https://www.linkedin.com/in/ada'],
      [
        '  www.linkedin.com/in/ada-l-123  ',
        'https://www.linkedin.com/in/ada-l-123',
      ],
      [
        'https://uk.linkedin.com/in/ada?trk=public#top',
        'https://www.linkedin.com/in/ada',
      ],
      [
        'linkedin.com/in/ada?next=https://example.net',
        'https://www.linkedin.com/in/ada',
      ],
      [
        'https://www.linkedin.com/in/ada?next=https://example.net',
        'https://www.linkedin.com/in/ada',
      ],
      [
        'https://www.linkedin.com/IN/ada/details/experience',
        'https://www.linkedin.com/in/ada',
      ],
      [
        'https://www.linkedin.com/in/jos%C3%A9',
        'https://www.linkedin.com/in/jos%C3%A9',
      ],
    ]) {
      expect(linkedinProfileUrl(typed), typed).toBe(stored);
    }
  });

  it('refuses links that are not profiles', () => {
    for (const typed of [
      '',
      '   ',
      'ada',
      'linkedin.com',
      'linkedin.com/in/',
      'linkedin.com/company/acme',
      'linkedin.com/pub/ada',
      'example.net/in/ada',
      'example.net/in/ada?next=https://www.linkedin.com/in/ada',
      'notlinkedin.com/in/ada',
      'linkedin.com.example.net/in/ada',
      'ftp://linkedin.com/in/ada',
      'javascript:alert(1)',
      // Userinfo before the host, split as in the Rust test.
      ['https://user:pass', 'www.linkedin.com/in/ada'].join('@'),
      ['https://www.linkedin.com', 'example.net/in/ada'].join('@'),
      `linkedin.com/in/${'a'.repeat(LINKEDIN_URL_MAX_CHARS)}`,
    ]) {
      expect(linkedinProfileUrl(typed), typed).toBeUndefined();
    }
  });
});

describe('contactRowDetail', () => {
  it('shows the company that tells namesakes apart', () => {
    expect(
      contactRowDetail({
        name: 'Pat Lee',
        email: 'pat@acme.example.com',
        companyName: 'Acme',
      })
    ).toBe('Acme');
  });

  it('shows the address when the person has no company', () => {
    expect(
      contactRowDetail({
        name: 'Pat Lee',
        email: 'pat@acme.example.com',
        companyName: '  ',
      })
    ).toBe('pat@acme.example.com');
  });

  it('leaves out an address the name already shows', () => {
    expect(
      contactRowDetail({ name: '', email: 'pat@acme.example.com' })
    ).toBeUndefined();
    expect(
      contactRowDetail({
        name: 'Pat@Acme.example.com',
        email: 'pat@acme.example.com',
      })
    ).toBeUndefined();
  });

  it('leaves out a company named by the domain of the address in the title', () => {
    expect(
      contactRowDetail({
        name: '',
        email: 'pat@acme.example.com',
        companyName: 'Acme.example.com',
      })
    ).toBeUndefined();
    expect(
      contactRowDetail({
        name: '',
        email: 'pat@acme.example.com',
        companyName: 'Acme',
      })
    ).toBe('Acme');
    expect(
      contactRowDetail({
        name: 'Pat Lee',
        email: 'pat@acme.example.com',
        companyName: 'acme.example.com',
      })
    ).toBe('acme.example.com');
  });

  it('shows the address when the company is the name', () => {
    expect(
      contactRowDetail({
        name: 'Acme',
        email: 'hello@acme.example.com',
        companyName: 'acme',
      })
    ).toBe('hello@acme.example.com');
  });

  it('shows nothing for a person with neither', () => {
    expect(contactRowDetail({ name: 'Pat Lee' })).toBeUndefined();
  });
});
