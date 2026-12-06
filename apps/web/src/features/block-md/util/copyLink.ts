import { toast } from '@core/component/Toast/Toast';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Telemetry } from '@macro-inc/observability';
import { ResultAsync } from 'neverthrow';

export type CopyLinkError = { kind: 'clipboard-unavailable'; cause: unknown };

/**
 * Copies a document link (to a snippet or a block) to the clipboard. Reports
 * a failure with a toast. Confirms success with a toast too when `confirm`
 * is set (the caller shows no other sign) and on touch, where the toolbar is
 * small and easily dismissed.
 */
export function copyLink(
  url: string,
  options?: { confirm?: boolean }
): ResultAsync<void, CopyLinkError> {
  return ResultAsync.fromPromise(
    navigator.clipboard.writeText(url),
    (cause): CopyLinkError => {
      Telemetry.error(cause, { surface: 'markdown-editor' });
      toast.failure('Could not copy link');
      return { kind: 'clipboard-unavailable', cause };
    }
  ).map(() => {
    if (options?.confirm || isTouchDevice())
      toast.success('Link copied to clipboard');
  });
}
