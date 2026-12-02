import { SERVER_HOSTS } from '@core/constant/servers';
import { fetchWithToken } from '@core/util/fetchWithToken';
import type { ObjectLike, ResultError } from '@core/util/result';
import { type BaseFetchErrorCode, statusError } from '@core/util/safeFetch';
import { err, type Result } from 'neverthrow';
import { match, P } from 'ts-pattern';
import {
  getCompleteTeamComputerSetupUrl,
  getRetryTeamComputerUrl,
} from './generated/client';
import type {
  ComputerRollout,
  ComputerStatus,
  ComputerUsage,
  PowerBody,
  PurchaseBody,
  Purchased,
  PurchaseOffers,
  ReleaseBody,
} from './generated/schemas';
import {
  type PurchaseRefusalErrorCode,
  readPurchaseRefusal,
} from './purchase-refusal';

export type {
  ComputerSize,
  ComputerStatus,
  ComputerStatusKind,
  ComputerUsage,
  PurchaseBody as PurchaseComputerRequest,
  SetupStep,
  SizeOffer,
} from './generated/schemas';

/** The team's subscription is trialing: computers are for paying teams. */
export const TEAM_ON_TRIAL = 'TEAM_ON_TRIAL';
type TeamOnTrialErrorCode = typeof TEAM_ON_TRIAL;

/** The team has no paid Macro plan, which a computer needs (422). */
export const NO_PAID_PLAN = 'NO_PAID_PLAN';

/** Computers are not rolled out to this team (a 403 without a code). */
export const ROLLOUT_DISABLED = 'ROLLOUT_DISABLED';

/** Computers aren't available here right now: no host is attached (503). */
export const COMPUTERS_UNAVAILABLE = 'COMPUTERS_UNAVAILABLE';

/** Reading the team's plan from Macro's billing provider failed (502);
 *  trying again usually works. */
export const BILLING_PROVIDER_FAILED = 'BILLING_PROVIDER_FAILED';

/** No answer within {@link REQUEST_TIMEOUT_MS}. */
export const TIMED_OUT = 'TIMED_OUT';

/** Why a computer request was refused, for every computer request. */
type ComputerRequestErrorCode =
  | TeamOnTrialErrorCode
  | typeof NO_PAID_PLAN
  | typeof ROLLOUT_DISABLED
  | typeof BILLING_PROVIDER_FAILED
  | typeof TIMED_OUT;

type OffersErrorCode = ComputerRequestErrorCode | typeof COMPUTERS_UNAVAILABLE;

type PurchaseComputerErrorCode =
  | ComputerRequestErrorCode
  | 'PURCHASE_CONFLICT'
  | 'SALES_UNAVAILABLE';

type ReleaseComputerErrorCode = 'NAME_MISMATCH' | typeof TIMED_OUT;

/**
 * How long any computer request may take. The plan check and fleet calls
 * sit behind these, and a request that never answers must not leave the
 * purchase flow waiting.
 */
export const REQUEST_TIMEOUT_MS = 15_000;

const base = `${SERVER_HOSTS['auth-service']}/team/computers`;

const computerUrl = (id: string, action: string) =>
  `${base}/${encodeURIComponent(id)}/${action}`;

/**
 * Runs `request` with a signal that aborts after {@link REQUEST_TIMEOUT_MS}.
 * An abort surfaces from fetch as an unnamed failure; this names it.
 */
async function withinDeadline<T extends ObjectLike, Code extends string>(
  request: (
    signal: AbortSignal
  ) => Promise<Result<T, ResultError<BaseFetchErrorCode | Code>[]>>
): Promise<
  Result<T, ResultError<BaseFetchErrorCode | Code | typeof TIMED_OUT>[]>
> {
  const controller = new AbortController();
  const timer = setTimeout(
    () =>
      controller.abort(new DOMException('Request timed out', 'TimeoutError')),
    REQUEST_TIMEOUT_MS
  );
  try {
    const result = await request(controller.signal);
    if (result.isErr() && controller.signal.aborted) {
      return err([
        { code: TIMED_OUT, message: 'Macro did not answer in time.' },
      ]);
    }
    return result;
  } finally {
    clearTimeout(timer);
  }
}

/** The server's `code`, when its error body carries one. */
async function errorCode(response: Response): Promise<string | undefined> {
  const body: unknown = await response.json().catch(() => undefined);
  if (typeof body !== 'object' || body === null || !('code' in body))
    return undefined;
  return typeof body.code === 'string' ? body.code : undefined;
}

/**
 * The refusals every computer request shares: a trialing team (403 with
 * `team_on_trial`), a team outside the rollout (any other 403), a team with
 * no paid plan (422), and a billing provider failure (502). Any other 5xx is
 * a server error; the rest is the caller's to word.
 */
async function sharedComputerError(
  response: Response
): Promise<
  ResultError<BaseFetchErrorCode | ComputerRequestErrorCode> | undefined
> {
  if (response.status === 403) {
    const code = await errorCode(response);
    return code === 'team_on_trial'
      ? {
          code: TEAM_ON_TRIAL,
          message:
            'Computers are available on paid plans. Your team is on a trial.',
        }
      : {
          code: ROLLOUT_DISABLED,
          message: "Computers aren't available for this account.",
        };
  }
  return match(response.status)
    .returnType<
      ResultError<BaseFetchErrorCode | ComputerRequestErrorCode> | undefined
    >()
    .with(422, () => ({
      code: NO_PAID_PLAN,
      message: 'Your team has no paid Macro plan to add a computer to.',
    }))
    .with(502, () => ({
      code: BILLING_PROVIDER_FAILED,
      message: "Macro's billing provider didn't answer.",
    }))
    .with(P.number.gte(500), () => statusError(500))
    .otherwise(() => undefined);
}

async function offersError(
  response: Response
): Promise<ResultError<BaseFetchErrorCode | OffersErrorCode>> {
  if (response.status === 503) {
    return {
      code: COMPUTERS_UNAVAILABLE,
      message: "Computers aren't available right now. Try again later.",
    };
  }
  return (await sharedComputerError(response)) ?? statusError(response.status);
}

/**
 * The shared purchase refusals first (no room, an invite in progress);
 * otherwise 409 is a purchase key that belongs to another purchase.
 */
async function purchaseError(
  response: Response
): Promise<
  ResultError<
    BaseFetchErrorCode | PurchaseComputerErrorCode | PurchaseRefusalErrorCode
  >
> {
  const refused = await readPurchaseRefusal(response);
  if (refused) return refused;
  return match(response.status)
    .returnType<
      Promise<ResultError<BaseFetchErrorCode | PurchaseComputerErrorCode>>
    >()
    .with(409, async () => ({
      code: 'PURCHASE_CONFLICT',
      message:
        'That size just sold out, or an earlier attempt is still being confirmed.',
    }))
    .with(503, async () => ({
      code: 'SALES_UNAVAILABLE',
      message: "Computers can't be bought right now. Try again later.",
    }))
    .otherwise(
      async () =>
        (await sharedComputerError(response)) ?? statusError(response.status)
    );
}

async function releaseError(
  response: Response
): Promise<ResultError<BaseFetchErrorCode | ReleaseComputerErrorCode>> {
  if (response.status === 400) {
    return {
      code: 'NAME_MISMATCH',
      message: "The name you typed doesn't match this computer.",
    };
  }

  return statusError(response.status);
}

/**
 * The caller's current team's Macro computers. Writes need team admin. Every
 * request gives up after {@link REQUEST_TIMEOUT_MS} with `TIMED_OUT`.
 */
export const computersClient = {
  list: () =>
    withinDeadline((signal) =>
      fetchWithToken<ComputerStatus[]>(base, { signal })
    ),
  /** Each computer's CPU and memory over the last day. */
  usage: () =>
    withinDeadline((signal) =>
      fetchWithToken<ComputerUsage[]>(`${base}/usage`, { signal })
    ),
  /** Whether computers are rolled out to the caller (flag or dev allowlist). */
  rollout: () =>
    withinDeadline((signal) =>
      fetchWithToken<ComputerRollout>(`${base}/rollout`, { signal })
    ),
  /** Every size the team may get, with its specs and availability. */
  offers: () =>
    withinDeadline((signal) =>
      fetchWithToken<PurchaseOffers, OffersErrorCode>(
        `${base}/purchase-offers`,
        { signal, errorResponseHandler: offersError }
      )
    ).then((result) => result.map((offers) => offers.sizes)),
  purchase: (request: PurchaseBody) =>
    withinDeadline((signal) =>
      fetchWithToken<
        Purchased,
        PurchaseComputerErrorCode | PurchaseRefusalErrorCode
      >(base, {
        method: 'POST',
        body: JSON.stringify(request),
        signal,
        errorResponseHandler: purchaseError,
      })
    ),
  setPower: (id: string, on: boolean) =>
    withinDeadline((signal) =>
      fetchWithToken<ComputerStatus>(computerUrl(id, 'power'), {
        method: 'POST',
        body: JSON.stringify({ on } satisfies PowerBody),
        signal,
      })
    ),
  release: (id: string, confirmName: string) =>
    withinDeadline((signal) =>
      fetchWithToken<ComputerStatus, ReleaseComputerErrorCode>(
        computerUrl(id, 'release'),
        {
          method: 'POST',
          body: JSON.stringify({ confirmName } satisfies ReleaseBody),
          signal,
          errorResponseHandler: releaseError,
        }
      )
    ),
  /** Sets a failed computer up again. */
  retry: (id: string) =>
    withinDeadline((signal) =>
      fetchWithToken<ComputerStatus>(
        `${SERVER_HOSTS['auth-service']}${getRetryTeamComputerUrl(encodeURIComponent(id))}`,
        { method: 'POST', signal }
      )
    ),
  completeSetup: (id: string) =>
    withinDeadline((signal) =>
      fetchWithToken<ComputerStatus>(
        `${SERVER_HOSTS['auth-service']}${getCompleteTeamComputerSetupUrl(encodeURIComponent(id))}`,
        { method: 'POST', signal }
      )
    ),
};
