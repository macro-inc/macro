import { describe, expect, it } from 'vitest';
import { includeCurrentUser } from './pipeline';
import {
  contactCompany,
  newRecordChoice,
  recordChoiceProblem,
  recordDetail,
} from './pipeline-record';

const companies = [{ id: 'acme', domain: 'Acme.com' }];

describe('newRecordChoice', () => {
  it('puts a searched domain in the domain and names the company after it', () => {
    expect(newRecordChoice('company', ' Acme.com ')).toEqual({
      kind: 'new-company',
      name: 'Acme',
      domain: 'acme.com',
    });
  });

  it('takes any other company search as the name', () => {
    expect(newRecordChoice('company', 'Acme Corp')).toEqual({
      kind: 'new-company',
      name: 'Acme Corp',
      domain: '',
    });
  });

  it('puts a searched email in the email and anything else in the name', () => {
    expect(newRecordChoice('contact', 'Jane@Acme.com')).toEqual({
      kind: 'new-contact',
      name: '',
      email: 'jane@acme.com',
    });
    expect(newRecordChoice('contact', 'Jane Doe')).toEqual({
      kind: 'new-contact',
      name: 'Jane Doe',
      email: '',
    });
  });
});

describe('contactCompany', () => {
  it("finds the company by the email's domain", () => {
    expect(contactCompany(' JANE@acme.com', companies)).toEqual(companies[0]);
    expect(contactCompany('jane@other.com', companies)).toBeUndefined();
    expect(contactCompany('not an email', companies)).toBeUndefined();
  });
});

describe('recordChoiceProblem', () => {
  it('accepts an existing record as is', () => {
    expect(
      recordChoiceProblem(
        { kind: 'existing', record: { id: 'acme', name: '', detail: '' } },
        []
      )
    ).toBeUndefined();
  });

  it('requires a company name and validates a supplied domain', () => {
    expect(
      recordChoiceProblem(
        { kind: 'new-company', name: ' ', domain: 'acme.com' },
        []
      )
    ).toEqual({ field: 'name', message: 'Enter a company name' });
    expect(
      recordChoiceProblem(
        { kind: 'new-company', name: 'Acme', domain: 'https://acme' },
        []
      )
    ).toEqual({
      field: 'domain',
      message: 'Enter a valid domain like acme.com',
    });
    expect(
      recordChoiceProblem(
        { kind: 'new-company', name: 'Acme', domain: 'acme.com' },
        []
      )
    ).toBeUndefined();
  });

  it('requires an explicit company choice even when the email domain matches', () => {
    expect(
      recordChoiceProblem(
        { kind: 'new-contact', name: '', email: 'jane@acme.com' },
        companies
      )
    ).toEqual({ field: 'name', message: 'Enter a name' });
    expect(
      recordChoiceProblem(
        { kind: 'new-contact', name: 'Jane', email: 'jane' },
        companies
      )
    ).toEqual({
      field: 'email',
      message: 'Enter an email like jane@example.com',
    });
    expect(
      recordChoiceProblem(
        { kind: 'new-contact', name: 'Jane', email: 'jane@Other.com' },
        companies
      )
    ).toEqual({
      field: 'company',
      message: 'Choose a company for this contact',
    });
    expect(
      recordChoiceProblem(
        { kind: 'new-contact', name: 'Jane', email: 'jane@acme.com' },
        companies
      )
    ).toEqual({
      field: 'company',
      message: 'Choose a company for this contact',
    });
  });
});

describe('recordDetail', () => {
  it('hides a detail that repeats the name', () => {
    expect(
      recordDetail({
        id: 'n',
        name: '43north.studio',
        detail: '43North.Studio ',
      })
    ).toBe('');
  });

  it('keeps a detail that adds to the name', () => {
    expect(
      recordDetail({ id: 'g', name: 'Globex', detail: 'globex.com' })
    ).toBe('globex.com');
  });
});

it('accepts name-only companies and explicit cross-domain contact links', () => {
  expect(
    recordChoiceProblem({ kind: 'new-company', name: 'Acme', domain: '' }, [])
  ).toBeUndefined();
  expect(
    recordChoiceProblem(
      {
        kind: 'new-contact',
        name: 'Jane',
        email: 'jane@example.com',
        companyId: 'acme',
      },
      [{ id: 'acme' }]
    )
  ).toBeUndefined();
  expect(
    recordChoiceProblem(
      {
        kind: 'new-contact',
        name: 'Jane',
        email: 'jane@example.com',
        companyId: 'missing',
      },
      [{ id: 'acme' }]
    )
  ).toEqual({
    field: 'company',
    message: 'Choose a company for this contact',
  });
});

describe('includeCurrentUser', () => {
  const viewer = { id: 'macro|morgan@example.com', name: 'Morgan' };
  const teammate = { id: 'macro|alice@example.com', name: 'Alice' };

  it('prepends the signed-in user when absent from the directory window', () => {
    expect(includeCurrentUser([teammate], viewer)).toEqual([viewer, teammate]);
  });

  it('keeps the directory entry for the signed-in user without adding another', () => {
    const existing = { id: 'macro|morgan@example.com', name: 'Morgan Reyes' };
    expect(includeCurrentUser([teammate, existing], viewer)).toEqual([
      teammate,
      existing,
    ]);
  });

  it('leaves the list unchanged when the signed-in user is not loaded', () => {
    expect(includeCurrentUser([teammate], undefined)).toEqual([teammate]);
  });
});
