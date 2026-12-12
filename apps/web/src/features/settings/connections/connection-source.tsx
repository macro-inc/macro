import { t } from '@app/lib/i18n';
import InfoIcon from '@icon/system/regular/info.svg';
import type { ConnectorSource } from '@queries/connectors';
import { Badge, cn, confirmDialog, Tooltip } from '@ui';
import { Show } from 'solid-js';
import { match } from 'ts-pattern';

/**
 * Who provides a connection, as the server says: Macro (anything Macro runs
 * the sign-in for: its own integrations, its built-in app directory and Macro
 * Connect), a third party, or a custom server the user added by URL. The page
 * renders it as given and never second-guesses it.
 */
export type ConnectionSource = ConnectorSource;

/** What a notice is about: the app, and a server's address. */
export type SourceSubject = {
  /** The app's or server's display name. */
  app: string;
  /** A server added by URL: its address, shown as the party handling it. */
  host?: string;
};

/**
 * The provider as the page names it, and the only place a source becomes
 * words: "Macro" (Macro's own integrations, its built-in vendor servers and
 * Macro Connect included), a third party by its name, or "Custom" for a
 * server the user added by URL. A source id never reaches the user: one
 * newer than this build reads "Third party", as {@link isThirdParty} treats it.
 */
export function sourceName(source: ConnectionSource): string {
  return match(source)
    .with('macro', () => 'Macro')
    .with('nango', () => 'Nango')
    .with('pipedream', () => 'Pipedream')
    .with('composio', () => 'Composio')
    .with('custom', () => t('settingsIntegrations.customSource'))
    .exhaustive(() => t('settingsIntegrations.thirdPartySource'));
}

/**
 * Whether a third-party service, not Macro, keeps and handles the
 * connection. A source newer than this build counts as one, so it is never
 * hidden. A custom server is not: it gets its own notice.
 */
export function isThirdParty(
  source: ConnectionSource | undefined
): source is ConnectionSource {
  if (source === undefined) return false;
  return match(source)
    .with('macro', 'custom', () => false)
    .with('nango', 'pipedream', 'composio', () => true)
    .exhaustive(() => true);
}

/**
 * What the page tells the user about who handles a connection: for a third
 * party, that it, not Macro, stores and handles it; for a server added by
 * URL (`custom`, the only thing that source holds), that the user added it
 * themselves and it goes straight to its address (`host`, else the app's
 * name). Nothing for Macro's own.
 */
export function sourceNotice(
  source: ConnectionSource,
  subject: SourceSubject
): { title: string; body: string } | undefined {
  if (source === 'custom')
    return {
      title: t('settingsIntegrations.customTitle'),
      body: t('settingsIntegrations.customBody', {
        app: subject.app,
        party: subject.host ?? subject.app,
      }),
    };
  if (!isThirdParty(source)) return undefined;
  const party = sourceName(source);
  return {
    title: t('settingsIntegrations.thirdPartyTitle', { party }),
    body: t('settingsIntegrations.thirdPartyStoredBody', {
      app: subject.app,
      party,
    }),
  };
}

/**
 * What hovering or focusing a row's provider pill says: its notice where it
 * has one, otherwise who serves it.
 */
export function sourceHint(
  source: ConnectionSource,
  subject: SourceSubject
): string {
  const notice = sourceNotice(source, subject);
  if (notice) return `${notice.title}. ${notice.body}`;
  return t('settingsIntegrations.servedBy', { source: sourceName(source) });
}

/** A plain pill naming a row's provider. Hover or focus says more. */
export function SourceBadge(props: {
  source: ConnectionSource | undefined;
  subject: SourceSubject;
}) {
  return (
    <Show when={props.source}>
      {(source) => (
        <Tooltip
          label={sourceHint(source(), props.subject)}
          tabIndex={0}
          class="min-w-0 max-w-full rounded-full"
        >
          <Badge
            variant="outline"
            size="xs"
            class="min-w-0 max-w-full truncate text-ink-muted"
            data-source={source()}
          >
            {sourceName(source())}
          </Badge>
        </Tooltip>
      )}
    </Show>
  );
}

/**
 * The notice on who handles a connection (see {@link sourceNotice}): shown
 * before connecting through a third party and on the connection's own page.
 * Renders nothing for Macro's own.
 */
export function SourceNotice(props: {
  source: ConnectionSource;
  subject: SourceSubject;
  class?: string;
}) {
  return (
    <Show when={sourceNotice(props.source, props.subject)}>
      {(notice) => (
        <div
          role="note"
          class={cn(
            'flex items-start gap-2.5 rounded-lg border border-edge-muted px-3 py-2.5',
            props.class
          )}
        >
          <InfoIcon
            aria-hidden="true"
            class="mt-0.5 size-4 shrink-0 text-ink-muted"
          />
          <div class="flex min-w-0 flex-col gap-0.5 text-sm">
            <span class="font-medium text-ink">{notice().title}</span>
            <span class="text-pretty text-ink-muted">{notice().body}</span>
          </div>
        </div>
      )}
    </Show>
  );
}

/**
 * Before connecting something a third party would serve, show who that is
 * and let the user go on or stop. Anything else goes on at once.
 */
export async function confirmThirdPartyConnect(
  source: ConnectionSource | undefined,
  subject: SourceSubject
): Promise<boolean> {
  if (!isThirdParty(source)) return true;
  return await confirmDialog({
    title: t('settingsIntegrations.connectThirdPartyTitle', {
      app: subject.app,
    }),
    body: <SourceNotice source={source} subject={subject} />,
    confirmLabel: t('settingsIntegrations.connectThirdPartyContinue'),
  });
}
