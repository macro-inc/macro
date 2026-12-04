import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { writeClipboardData } from '@core/util/dataTransfer';

/** Copies a session's working branch, telling the person when it fails. */
export async function copyBranchName(branch: string): Promise<boolean> {
  const copied = await writeClipboardData({ 'text/plain': branch });
  if (!copied) toast.failure(t('entityActions.toastCopyFailed', { count: 1 }));
  return copied;
}
