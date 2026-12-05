import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import {
  currentQueryAccount,
  isCurrentQueryAccount,
} from '@queries/auth/account-scope';
import type { GithubPullRequestMergeOptions } from '@service-auth/generated/schemas';
import { type Accessor, createSignal } from 'solid-js';
import type { PrPageActions } from '../context/pr-page-actions';
import { pullRequestFailureMessage } from './create-merge-pull-request-action';
import type { PrActions } from './create-pr-actions';

type PrPageMergeOptions = {
  snapshot: Accessor<GithubPullRequestMergeOptions | undefined>;
  target: Accessor<string | undefined>;
  confirmStackChange?: (enabled: boolean) => Promise<boolean>;
};

/** Adapt existing REST actions without optimistic state or a second record owner. */
export function createPrPageActions(
  lifecycle: Pick<PrActions, 'all' | 'pending'> &
    Partial<Pick<PrActions, 'setMergeWhenReady'>>,
  options?: PrPageMergeOptions
): PrPageActions {
  const unavailable = { available: () => false };
  const [confirming, setConfirming] = createSignal(false);
  const autoMergeAvailable = () => {
    const snapshot = options?.snapshot();
    if (!snapshot || !lifecycle.setMergeWhenReady || !options?.target())
      return false;
    if (!lifecycle.all().some((action) => action.key === 'merge')) return false;
    if (snapshot.nativeStack && !options.confirmStackChange) return false;
    if (snapshot.mergeQueue.entry) return true;
    if (snapshot.autoMerge) return snapshot.viewerCanDisableAutoMerge;
    if (snapshot.mergeQueue.required) return !!snapshot.mergeQueue.mergeMethod;
    return (
      snapshot.autoMergeAllowed &&
      snapshot.viewerCanEnableAutoMerge &&
      !!snapshot.defaultMergeMethod &&
      snapshot.allowedMergeMethods.includes(snapshot.defaultMergeMethod)
    );
  };
  return {
    changeState: {
      available: () => lifecycle.all().some((action) => !action.disabledReason),
      availableFor: (key) =>
        lifecycle
          .all()
          .some((action) => action.key === key && !action.disabledReason),
      run: (key) => {
        if (
          confirming() ||
          (lifecycle.pending() && key !== 'retry-merge-status')
        )
          return;
        const action = lifecycle.all().find((item) => item.key === key);
        if (!action || action.disabledReason) return;
        action.run();
      },
    },
    pending: () => lifecycle.pending() || confirming(),
    mergeWhenReady:
      options && lifecycle.setMergeWhenReady
        ? {
            available: autoMergeAvailable,
            run: async (enabled) => {
              const snapshot = options?.snapshot();
              const target = options?.target();
              const account = currentQueryAccount();
              if (
                !snapshot ||
                !target ||
                !account ||
                lifecycle.pending() ||
                confirming() ||
                !autoMergeAvailable()
              )
                return;
              const next =
                enabled ?? !(snapshot.autoMerge || snapshot.mergeQueue.entry);
              if (snapshot.nativeStack) {
                setConfirming(true);
                try {
                  if (!(await options?.confirmStackChange?.(next))) return;
                } finally {
                  setConfirming(false);
                }
              }
              // A confirmation cannot migrate to another account, PR, or policy snapshot.
              if (
                !isCurrentQueryAccount(account) ||
                options?.target() !== target ||
                options.snapshot() !== snapshot ||
                lifecycle.pending() ||
                !autoMergeAvailable()
              )
                return;
              const method = snapshot.mergeQueue.required
                ? snapshot.mergeQueue.mergeMethod
                : snapshot.defaultMergeMethod;
              try {
                await lifecycle.setMergeWhenReady?.(
                  next,
                  next ? (method ?? undefined) : undefined,
                  snapshot.nativeStack === true
                );
              } catch (error) {
                if (isCurrentQueryAccount(account))
                  toast.failure(
                    pullRequestFailureMessage(
                      error,
                      t('prPage.autoMergeFailed')
                    )
                  );
              }
            },
          }
        : unavailable,
    rerunChecks: unavailable,
    comment: unavailable,
    reply: unavailable,
    addToReview: unavailable,
    submitReview: unavailable,
    resolveThread: unavailable,
    commitSuggestion: unavailable,
    markViewed: unavailable,
    linkTask: unavailable,
  };
}
