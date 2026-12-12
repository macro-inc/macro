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

const RECORD_VISIBILITY_REFUSALS = [
  'private_records_unavailable',
  'private_records_availability_unknown',
  'inherited',
  'shared_with_others',
  'no_ownership_evidence',
] as const;

/**
 * Why a change of who sees a CRM record was refused: the route's own code, or
 * `record_busy` when another change held the team's privacy lock.
 */
export type CrmRecordVisibilityErrorCode =
  | (typeof RECORD_VISIBILITY_REFUSALS)[number]
  | 'record_busy';

/** The coded refusal of a visibility read or change; other failures keep their status. */
export async function crmRecordVisibilityRefusal(response: Response) {
  if (![403, 409, 503].includes(response.status)) return undefined;
  const { body, message } = await errorBody(response);
  return match(body)
    .with({ code: P.union(...RECORD_VISIBILITY_REFUSALS) }, ({ code }) => ({
      code,
      message,
    }))
    .otherwise(() =>
      response.status === 503
        ? { code: 'record_busy' as const, message: 'try again' }
        : undefined
    );
}

/**
 * The code a refused CRM GraphQL create carries into the app. An archived
 * company's refusal shares CONFLICT with a taken address, so it gets its own.
 */
export function crmCreateErrorCode(
  extensions: Record<string, unknown> | undefined
): string {
  if (extensions?.companyArchived === true) return 'COMPANY_ARCHIVED';
  return String(extensions?.code ?? 'UNKNOWN');
}
