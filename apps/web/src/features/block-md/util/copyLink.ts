import { toast } from '@core/component/Toast/Toast';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Telemetry } from '@macro-inc/observability';

/**
 * Copies a document link (to a snippet or a block) to the clipboard. Reports
 * a failure with a toast; on touch, where the toolbar is small and easily
 * dismissed, confirms success with a toast too. Resolves whether it copied.
 */
export async function copyLink(url: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(url);
  } catch (error) {
    Telemetry.error(error, { surface: 'markdown-editor' });
    toast.failure('Could not copy link');
    return false;
  }
  if (isTouchDevice()) toast.success('Link copied to clipboard');
  return true;
}
