import { ThrownResultError } from '@core/util/result';
import type { PurchaseRefusalErrorCode } from '@service-auth/purchase-refusal';
import { match } from 'ts-pattern';

/**
 * The shared purchase refusal behind a failed Buy or Add, if it is one: the
 * code the buy and add-agent dialogs both answer in place. Nothing was bought
 * in any of them.
 */
export function purchaseRefusalOf(
  error: unknown
): PurchaseRefusalErrorCode | undefined {
  if (!(error instanceof ThrownResultError)) return undefined;
  return match(error.errors[0]?.code)
    .returnType<PurchaseRefusalErrorCode | undefined>()
    .with(
      'TEAM_ON_TRIAL',
      'PAYMENT_DECLINED',
      'NO_ROOM',
      'INVITE_IN_PROGRESS',
      (code) => code
    )
    .otherwise(() => undefined);
}

/**
 * Whether a no-room refusal made at `refusedAt` still stands for the offer
 * last fetched at `offerUpdatedAt`. With one computer for sale there is
 * nothing else to pick, so the refusal holds only until an offer read
 * answers at or after it: every read still under way when it is recorded
 * started after the server refused.
 */
export function noRoomStands(
  refusedAt: number | undefined,
  offerUpdatedAt: number
): boolean {
  return refusedAt !== undefined && offerUpdatedAt < refusedAt;
}
