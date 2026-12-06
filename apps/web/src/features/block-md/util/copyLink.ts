import { toast } from '@core/component/Toast/Toast';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Telemetry } from '@macro-inc/observability';

/**
 * Copies a document link (to a snippet or a block) to the clipboard. Reports
 * a failure with a toast. Confirms success with a toast too when `confirm`
 * is set (the caller shows no other sign) and on touch, where the toolbar is
 * small and easily dismissed. Resolves whether it copied.
 */
export async function copyLink(
  url: string,
  options?: { confirm?: boolean }
): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(url);
  } catch (error) {
    Telemetry.error(error, { surface: 'markdown-editor' });
    toast.failure('Could not copy link');
    return false;
  }
  if (options?.confirm || isTouchDevice())
    toast.success('Link copied to clipboard');
  return true;
}
