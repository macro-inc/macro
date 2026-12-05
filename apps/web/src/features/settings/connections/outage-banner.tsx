import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { pipedreamOutageBanner } from '@core/constant/featureFlags';
import WarningIcon from '@icon/system/regular/warning-circle.svg';
import { cn } from '@ui/utils/classname';
import { Show } from 'solid-js';

/**
 * A calm, persistent notice on Agents and at the top of Integrations while
 * third-party integrations are down. Not dismissible: it stays while the outage lasts and goes
 * away when the PostHog flag is switched off.
 */
export function ConnectorsOutageBanner(props: { class?: string }) {
  const flag = useFeatureFlag(pipedreamOutageBanner);
  return (
    <Show when={flag().enabled}>
      <ConnectorsOutageNotice class={props.class} />
    </Show>
  );
}

/** The notice itself, ungated. */
export function ConnectorsOutageNotice(props: { class?: string }) {
  return (
    <div
      role="status"
      class={cn(
        'flex items-start gap-3 rounded-xl border border-warning/30 bg-warning-bg px-4 py-3',
        props.class
      )}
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
