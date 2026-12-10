import { describe, expect, it } from 'vitest';
import { crmContactPhonesRefusal } from './crm-errors';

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
