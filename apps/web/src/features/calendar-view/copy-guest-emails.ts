import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { writeClipboardData } from '@core/util/dataTransfer';

/**
 * Copies guest addresses comma-separated, ready to paste into any To field.
 * Must be called from a user gesture. The copy button confirms success in
 * place; failures toast.
 */
export async function copyGuestEmails(emails: string[]) {
  const written = await writeClipboardData({ 'text/plain': emails.join(', ') });
  if (!written) toast.failure(t('calendar.copyGuestEmailsFailed'));
  return written;
}
