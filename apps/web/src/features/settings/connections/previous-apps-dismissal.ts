import {
  hidePromotion,
  isPromotionHiddenLocally,
} from '@app/features/sidebar-promotion/primitives/promotion';
import { useUserId } from '@core/context/user';
import type { PreviousApp } from '@queries/connectors';
import { usePromptDismissalsQuery } from '@queries/prompt-dismissals';

const PROMPT_PREFIX = 'previous-app:';
/** The longest prompt id the server accepts. */
const MAX_PROMPT_ID = 64;

/**
 * The prompt id a dismissal of the reconnect notice is kept under for one
 * app, in the server's prompt id alphabet (`[a-z0-9:_-]`, at most 64).
 */
export function previousAppPromptId(slug: string): string {
  const safe = slug.toLowerCase().replace(/[^a-z0-9:_-]/g, '-');
  return `${PROMPT_PREFIX}${safe}`.slice(0, MAX_PROMPT_ID);
}

/** The user's dismissed prompts, as the reconnect notice reads them. */
export type PromptDismissals = {
  /** Whether `promptId` was dismissed; `undefined` while that is unknown. */
  isDismissed: (promptId: string) => boolean | undefined;
  /** Dismiss `promptId` on every device. */
  dismiss: (promptId: string) => void;
};

/**
 * Whether the reconnect notice shows for `apps`: while at least one of them
 * was never dismissed. Dismissing it dismisses every app it names, so it
 * stays hidden as apps are reconnected and the list shrinks, and shows again
 * when an app it never named joins the list. `undefined` while it depends on
 * a dismissal still loading.
 */
export function previousAppsNoticeShown(
  apps: readonly Pick<PreviousApp, 'slug'>[],
  isDismissed: PromptDismissals['isDismissed']
): boolean | undefined {
  let unknown = false;
  for (const app of apps) {
    const dismissed = isDismissed(previousAppPromptId(app.slug));
    if (dismissed === false) return true;
    if (dismissed === undefined) unknown = true;
  }
  return unknown ? undefined : false;
}

/** Dismiss the reconnect notice for every app in `apps`. */
export function dismissPreviousApps(
  apps: readonly Pick<PreviousApp, 'slug'>[],
  dismiss: PromptDismissals['dismiss']
): void {
  for (const app of apps) dismiss(previousAppPromptId(app.slug));
}

/**
 * The user's prompt dismissals: stored on the server so they hold on every
 * device, mirrored in this browser so a dismissal hides at once and holds
 * while the server's list loads or is unreachable.
 */
export function usePromptDismissals(): PromptDismissals {
  const userId = useUserId();
  const server = usePromptDismissalsQuery();
  return {
    isDismissed: (promptId) => {
      if (isPromotionHiddenLocally(userId(), promptId)) return true;
      if (server.isError) return false;
      if (!server.isSuccess) return undefined;
      return server.data.dismissed.includes(promptId);
    },
    dismiss: (promptId) => hidePromotion(userId(), promptId),
  };
}
