import { statusError } from '@core/util/safeFetch';
import { match, P } from 'ts-pattern';
import { errorBody } from './databases';

/** CRM validation refusals explain the correction; other statuses stay generic. */
export async function crmValidationError(response: Response) {
  const fallback = statusError(response.status);
  if (response.status !== 400) return fallback;
  const { body } = await errorBody(response);
  return match(body)
    .with({ message: P.string }, ({ message }) => ({
      ...fallback,
      message: message || fallback.message,
    }))
    .otherwise(() => fallback);
}

const CONTACT_PHONES_ERROR_CODES = [
  'contact_phones_unavailable',
  'contact_phones_availability_unknown',
] as const;

/** A phone write refused by the rollout (off, or unread: try again). */
export type CrmContactPhonesErrorCode =
  (typeof CONTACT_PHONES_ERROR_CODES)[number];

/** The rollout's code on a refused phone write, so it isn't read as a lost record. */
export async function crmContactPhonesRefusal(response: Response) {
  if (response.status !== 403 && response.status !== 503) return undefined;
  const { body, message } = await errorBody(response);
  return match(body)
    .with({ code: P.union(...CONTACT_PHONES_ERROR_CODES) }, ({ code }) => ({
      code,
      message,
    }))
    .otherwise(() => undefined);
}
