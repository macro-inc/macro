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

describe('crmCreateErrorCode', () => {
  it('sets an archived company apart from other conflicts', () => {
    expect(
      crmCreateErrorCode({ code: 'CONFLICT', companyArchived: true })
    ).toBe('COMPANY_ARCHIVED');
    expect(crmCreateErrorCode({ code: 'CONFLICT' })).toBe('CONFLICT');
    expect(crmCreateErrorCode(undefined)).toBe('UNKNOWN');
  });
});
