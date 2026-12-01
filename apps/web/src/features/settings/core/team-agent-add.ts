import { ThrownResultError } from '@core/util/result';
import { match } from 'ts-pattern';
import { purchaseRefusalOf } from '../computers/core/purchase-refusal';

/** Refusals that are neither a decline nor a full host. */
export type AddRefusal =
  | 'invalid'
  | 'not_enabled'
  | 'on_trial'
  | 'unavailable'
  | 'in_progress'
  | 'confirming'
  | 'has_computer'
  | 'repository'
  | 'unknown';

/** How a refused invite or purchase reads where it was asked for. */
export type Refusal =
  | { kind: 'declined' }
  | { kind: 'no_room' }
  | { kind: 'refused'; reason: AddRefusal };

/**
 * The reading of a refused invite or computer purchase: the purchase
 * refusals the buy dialog shares, then the invite's own.
 */
export function addRefusal(error: unknown): Refusal {
  const shared = purchaseRefusalOf(error);
  if (shared)
    return match(shared)
      .returnType<Refusal>()
      .with('PAYMENT_DECLINED', () => ({ kind: 'declined' }))
      .with('NO_ROOM', () => ({ kind: 'no_room' }))
      .with('TEAM_ON_TRIAL', () => ({ kind: 'refused', reason: 'on_trial' }))
      .with('INVITE_IN_PROGRESS', () => ({
        kind: 'refused',
        reason: 'in_progress',
      }))
      .with('PURCHASE_CONFIRMING', () => ({
        kind: 'refused',
        reason: 'confirming',
      }))
      .with('HAS_COMPUTER', () => ({ kind: 'refused', reason: 'has_computer' }))
      .exhaustive();
  if (!(error instanceof ThrownResultError))
    return { kind: 'refused', reason: 'unknown' };
  return match(error.errors[0]?.code)
    .returnType<Refusal>()
    .with('INVALID_AGENT', () => ({ kind: 'refused', reason: 'invalid' }))
    .with('AGENTS_NOT_ENABLED', () => ({
      kind: 'refused',
      reason: 'not_enabled',
    }))
    .with('COMPUTER_UNAVAILABLE', () => ({
      kind: 'refused',
      reason: 'unavailable',
    }))
    .with('REPOSITORY_FAILED', () => ({
      kind: 'refused',
      reason: 'repository',
    }))
    .otherwise(() => ({ kind: 'refused', reason: 'unknown' }));
}
