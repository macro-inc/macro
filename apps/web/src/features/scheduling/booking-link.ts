import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { writeClipboardData } from '@core/util/dataTransfer';
import { getWebOrigin } from '@core/util/webOrigin';
import type { SchedulingProfile } from './core/types';

export function schedulingLink(
  profile: Pick<SchedulingProfile, 'id'>,
  slug?: string
) {
  return `${getWebOrigin()}/app/book/${encodeURIComponent(profile.id)}${slug ? `/${encodeURIComponent(slug)}` : ''}`;
}

/**
 * Copies a booking link and resolves to whether it copied; failures toast.
 * `silent` skips the success toast: copy buttons check in place and menu rows
 * close, so every current caller passes it.
 */
export async function copyBookingLink(
  profile: Pick<SchedulingProfile, 'id'>,
  slug?: string,
  options: { silent?: boolean } = {}
) {
  const copied = await writeClipboardData({
    'text/plain': schedulingLink(profile, slug),
  });
  if (!copied) toast.failure(t('calendar.bookingLinkCopyError'));
  else if (!options.silent) toast.success(t('entityActions.toastLinkCopied'));
  return copied;
}
