import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { formatLocale, t } from '@app/lib/i18n';
import { pipedreamOutageBanner } from '@core/constant/featureFlags';
import WarningIcon from '@icon/system/regular/warning-circle.svg';
import XIcon from '@phosphor/x.svg';
import {
  type ReplacedApp,
  useConnectV2State,
  useReplacedConnectors,
} from '@queries/connectors';
import { Button } from '@ui/components/Button';
import { cn } from '@ui/utils/classname';
import { type Accessor, Match, Show, Switch } from 'solid-js';
import { type OutageFlag, useOutageDismissal } from './outage-dismissal';

/** Where a dismissal of the reconnect notice is remembered. */
export const REPLACED_DISMISSAL_KEY = 'macro:connect-v2-reconnect:dismissed';
const REPLACED_NOTICE_ID = 'connect-v2-reconnect';

/**
 * A calm notice on Agents, agent sessions, Home and at the top of Integrations
 * about the user's third-party connections.
 *
 * Off `connect-v2`, it is the outage notice while third-party integrations
 * are down; it goes away when the PostHog flag is switched off. Integrations
 * keeps it while the outage lasts; with `dismissible` it has a close button,
 * and dismissing any dismissible notice hides all of them until the next
 * outage.
 *
 * On `connect-v2` the outage never applies: instead, a user whose old
 * connections no longer count is told which apps to reconnect, until they
 * dismiss it (anywhere, which hides it everywhere). Nothing shows while the
 * flag loads.
 */
export function ConnectorsOutageBanner(props: {
  class?: string;
  dismissible?: boolean;
}) {
  const connectV2 = useConnectV2State();
  return (
    <Switch>
      <Match when={connectV2() === 'on'}>
        <ReplacedNotice class={props.class} />
      </Match>
      <Match when={connectV2() === 'off'}>
        <OutageBanner class={props.class} dismissible={props.dismissible} />
      </Match>
    </Switch>
  );
}

function OutageBanner(props: { class?: string; dismissible?: boolean }) {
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

function ReplacedNotice(props: { class?: string }) {
  const replaced = useReplacedConnectors(() => true);
  const dismissal = useOutageDismissal(
    () => ({
      enabled: replaced.apps().length > 0,
      loading: replaced.loading(),
      payload: undefined,
    }),
    REPLACED_NOTICE_ID,
    REPLACED_DISMISSAL_KEY
  );
  return (
    <Show when={dismissal.visible()}>
      <ReplacedConnectionsNotice
        apps={replaced.apps()}
        class={props.class}
        onDismiss={dismissal.dismiss}
      />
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

/** The outage notice itself, ungated. With `onDismiss`, it has a close button. */
export function ConnectorsOutageNotice(props: {
  class?: string;
  onDismiss?: () => void;
}) {
  return (
    <ConnectorsNotice class={props.class} onDismiss={props.onDismiss}>
      {t('settingsIntegrations.pipedreamOutage')}
    </ConnectorsNotice>
  );
}

/** The reconnect notice itself, ungated, naming `apps`. */
export function ReplacedConnectionsNotice(props: {
  apps: readonly ReplacedApp[];
  class?: string;
  onDismiss?: () => void;
}) {
  const names = () =>
    new Intl.ListFormat(formatLocale(), {
      style: 'short',
      type: 'unit',
    }).format(props.apps.map((app) => app.name));
  return (
    <ConnectorsNotice class={props.class} onDismiss={props.onDismiss}>
      {t('settingsIntegrations.replacedConnections', { apps: names() })}
    </ConnectorsNotice>
  );
}

function ConnectorsNotice(props: {
  class?: string;
  onDismiss?: () => void;
  children: string;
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
        {props.children}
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
