import { match } from 'ts-pattern';

export type ApprovalRequestStatus =
  | 'open'
  | 'approved'
  | 'declined'
  | 'expired';

/** An approval request's live state for one viewer. */
export type ApprovalRequestState = {
  requestId: string;
  status: ApprovalRequestStatus;
  answeredBy: string | null;
  answeredAt: string | null;
  expiresAt: string;
  /** The viewer may answer: someone the agent asked, while it is open. */
  canAnswer: boolean;
};

/** What an approval card shows. */
export type ApprovalCardState =
  | { t: 'loading' }
  | { t: 'unavailable' }
  | { t: 'open'; canAnswer: boolean }
  | { t: 'approved'; by: string | null; at: string | null }
  | { t: 'declined'; by: string | null }
  | { t: 'expired' };

/**
 * The card's state from the live state, if it has loaded. An open request
 * past its expiry reads as expired before the server says so, and nobody can
 * answer it then.
 */
export function approvalCardState(
  state: ApprovalRequestState | 'loading' | 'unavailable',
  now: number
): ApprovalCardState {
  if (state === 'loading') return { t: 'loading' };
  if (state === 'unavailable') return { t: 'unavailable' };
  return match(state.status)
    .returnType<ApprovalCardState>()
    .with('open', () =>
      Date.parse(state.expiresAt) <= now
        ? { t: 'expired' }
        : { t: 'open', canAnswer: state.canAnswer }
    )
    .with('approved', () => ({
      t: 'approved',
      by: state.answeredBy,
      at: state.answeredAt,
    }))
    .with('declined', () => ({ t: 'declined', by: state.answeredBy }))
    .with('expired', () => ({ t: 'expired' }))
    .exhaustive();
}
