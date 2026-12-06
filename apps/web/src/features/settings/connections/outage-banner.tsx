import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { pipedreamOutageBanner } from '@core/constant/featureFlags';
import WarningIcon from '@icon/system/regular/warning-circle.svg';
import XIcon from '@phosphor/x.svg';
import { Button } from '@ui/components/Button';
import { cn } from '@ui/utils/classname';
import { type Accessor, Show } from 'solid-js';
import { type OutageFlag, useOutageDismissal } from './outage-dismissal';

/** Pipedream's status page: where the notice's Learn more goes. */
const PIPEDREAM_STATUS_URL = 'https://status.pipedream.com';

/**
 * A calm notice on Agents, agent sessions, Home and at the top of Integrations
 * while third-party integrations are down; it goes away when the PostHog flag
 * is switched off. Integrations keeps it while the outage lasts; with
 * `dismissible` it has a close button, and dismissing any dismissible notice
 * hides all of them until the next outage.
 */
export function ConnectorsOutageBanner(props: {
  class?: string;
  dismissible?: boolean;
}) {
  const flag = useFeatureFlag(pipedreamOutageBanner);
  return (
    <Show
      when={props.dismissible}
      fallback={
        <Show when={flag().enabled}>
          <ConnectorsOutageNotice class={props.class} />
        </Show>
      }
    >
      <DismissibleNotice flag={flag} class={props.class} />
    </Show>
  );
}

function DismissibleNotice(props: {
  flag: Accessor<OutageFlag>;
  class?: string;
}) {
  const dismissal = useOutageDismissal(
    () => props.flag(),
    pipedreamOutageBanner.key
  );
  return (
    <Show when={dismissal.visible()}>
      <ConnectorsOutageNotice
        class={props.class}
        onDismiss={dismissal.dismiss}
      />
    </Show>
  );
}

/**
 * Keeps a mouse press on the close button from taking the keyboard: the
 * notice goes away under it, and focus would fall to the page.
 */
const keepKeyboard = (event: MouseEvent) => event.preventDefault();

/** The notice itself, ungated. With `onDismiss`, it shows a close button. */
export function ConnectorsOutageNotice(props: {
  class?: string;
  onDismiss?: () => void;
}) {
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
        {t('settingsIntegrations.pipedreamOutage')}{' '}
        <a
          class="rounded-sm font-medium underline underline-offset-2 hover:text-ink-muted focus-visible:outline-1 focus-visible:outline-offset-2 focus-visible:outline-ink-muted"
          href={PIPEDREAM_STATUS_URL}
          target="_blank"
          rel="noopener noreferrer"
        >
          {t('settingsIntegrations.pipedreamOutageLearnMore')}
        </a>
      </p>
      <Show when={props.onDismiss}>
        <Button
          variant="ghost"
          size="icon-xs"
          class="shrink-0 self-center"
          aria-label={t('common.dismiss')}
          onClick={() => props.onDismiss?.()}
          onMouseDown={keepKeyboard}
        >
          <XIcon class="size-4" aria-hidden="true" />
        </Button>
      </Show>
    </div>
  );
}
