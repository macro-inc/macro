import { describe, expect, it } from 'vitest';
import {
  crmContactPhonesRefusal,
  crmCreateErrorCode,
  crmRecordVisibilityRefusal,
} from './crm-errors';

const answer = (status: number, body: unknown) =>
  new Response(JSON.stringify(body), { status });

describe('crmContactPhonesRefusal', () => {
  it('keeps the rollout code of a refused phone write', async () => {
    await expect(
      crmContactPhonesRefusal(
        answer(403, {
          code: 'contact_phones_unavailable',
          message: 'phone numbers are not available',
        })
      )
    ).resolves.toMatchObject({ code: 'contact_phones_unavailable' });
    await expect(
      crmContactPhonesRefusal(
        answer(503, {
          code: 'contact_phones_availability_unknown',
          message: 'try again',
        })
      )
    ).resolves.toMatchObject({ code: 'contact_phones_availability_unknown' });
  });

  it('leaves lost access and missing records to the status', async () => {
    await expect(
      crmContactPhonesRefusal(
        answer(403, {
          message: 'CRM access is not enabled for this team member',
        })
      )
    ).resolves.toBeUndefined();
    await expect(
      crmContactPhonesRefusal(
        answer(404, { code: 'contact_phones_unavailable', message: '' })
      )
    ).resolves.toBeUndefined();
  });
});

describe('crmRecordVisibilityRefusal', () => {
  it('keeps the code of a refused visibility change', async () => {
    for (const [status, code] of [
      [403, 'private_records_unavailable'],
      [503, 'private_records_availability_unknown'],
      [409, 'inherited'],
      [409, 'shared_with_others'],
      [409, 'no_ownership_evidence'],
    ] as const) {
      await expect(
        crmRecordVisibilityRefusal(answer(status, { code, message: 'no' }))
      ).resolves.toMatchObject({ code });
    }
  });

  it('reads a held privacy lock as busy', async () => {
    await expect(
      crmRecordVisibilityRefusal(answer(503, { message: 'busy' }))
    ).resolves.toMatchObject({ code: 'record_busy' });
  });

  it('leaves lost access and missing records to the status', async () => {
    await expect(
      crmRecordVisibilityRefusal(
        answer(403, {
          message: 'CRM access is not enabled for this team member',
        })
      )
    ).resolves.toBeUndefined();
    await expect(
      crmRecordVisibilityRefusal(
        answer(404, { code: 'inherited', message: '' })
      )
    ).resolves.toBeUndefined();
  });
});

const TEAM_ONLY = { private: false, details: false };
const coded = (extensions: Record<string, unknown>) =>
  crmCreateErrorCode({ extensions, message: 'Refused' }, TEAM_ONLY);

describe('crmCreateErrorCode', () => {
  it('sets an archived company apart from other conflicts', () => {
    expect(coded({ code: 'CONFLICT', companyArchived: true })).toBe(
      'COMPANY_ARCHIVED'
    );
    expect(coded({ code: 'CONFLICT' })).toBe('CONFLICT');
    expect(crmCreateErrorCode({ message: 'Failed' }, TEAM_ONLY)).toBe(
      'UNKNOWN'
    );
  });

  it('names why Just me was refused, as the visibility route does', () => {
    expect(
      coded({
        code: 'PRIVATE_RECORD_REFUSED',
        refusal: 'shared_with_others',
      })
    ).toBe('shared_with_others');
    expect(coded({ code: 'PRIVATE_RECORD_REFUSED', refusal: 'later' })).toBe(
      'PRIVATE_RECORD_REFUSED'
    );
    expect(coded({ code: 'PRIVATE_RECORDS_UNAVAILABLE' })).toBe(
      'PRIVATE_RECORDS_UNAVAILABLE'
    );
  });

  it('says what an older server could not take, whichever new field it names', () => {
    const refused = (
      field: string,
      sent: { private: boolean; details: boolean }
    ) =>
      crmCreateErrorCode(
        {
          message: `Invalid value for argument "input", unknown field "${field}" of type "CreateCrmContactInput"`,
        },
        sent
      );
    for (const field of ['visibility', 'role', 'linkedinUrl', 'phones']) {
      expect(refused(field, { private: true, details: false })).toBe(
        'CREATE_VISIBILITY_UNSUPPORTED'
      );
      expect(refused(field, { private: false, details: true })).toBe(
        'CREATE_DETAILS_UNSUPPORTED'
      );
      expect(refused(field, { private: true, details: true })).toBe(
        'CREATE_JUST_ME_AND_DETAILS_UNSUPPORTED'
      );
    }
    expect(refused('nickname', { private: true, details: true })).toBe(
      'UNKNOWN'
    );
  });
});
