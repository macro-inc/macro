import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { pipedreamOutageBanner } from '@core/constant/featureFlags';
import WarningIcon from '@icon/system/regular/warning-circle.svg';
import { Show } from 'solid-js';

/**
 * A calm, persistent notice at the top of Integrations while our connector
 * provider is down. Not dismissible: it stays while the outage lasts and goes
 * away when the PostHog flag is switched off.
 */
export function ConnectorsOutageBanner() {
  const flag = useFeatureFlag(pipedreamOutageBanner);
  return (
    <Show when={flag().enabled}>
      <ConnectorsOutageNotice />
    </Show>
  );
}

/** The notice itself, ungated. */
export function ConnectorsOutageNotice() {
  return (
    <div
      role="status"
      class="flex items-start gap-3 rounded-xl border border-warning/30 bg-warning-bg px-4 py-3"
    >
      <span
        aria-hidden="true"
        class="flex size-6 shrink-0 items-center justify-center rounded-full bg-warning/20 text-amber-ink"
      >
        <WarningIcon class="size-4" />
      </span>
      <p class="min-w-0 flex-1 text-pretty text-sm leading-6 text-ink">
        {t('settingsIntegrations.pipedreamOutage')}
      </p>
    </div>
  );
}
