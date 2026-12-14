import { DOCS_BASE } from '@app/constants/docs-links';
import { t } from '@app/lib/i18n';
import { useUserId } from '@core/context/user';
import { type useAddInboxFlow, useEmailLinksStatus } from '@core/email-link';
import { reconnectScopes } from '@core/email-link/consent';
import { fireAndForget } from '@core/util/fireAndForget';
import EmptyStateEmailGraphic from '@design/empty-state-email.svg';
import EmptyStateInboxTrayGraphic from '@design/empty-state-inbox-tray.svg';
import EmptyStateNoFilterMatchGraphic from '@design/empty-state-no-filter-match.svg';
import EmptyStateNoSearchMatchGraphic from '@design/empty-state-no-search-match.svg';
import { FOCUS_WINDOW_DAYS } from '@queries/email/focus';
import { useEmailLinksQuery, useInboxSuggestion } from '@queries/email/link';
import { queryReadyGate } from '@queries/gate';
import type { Link } from '@service-email/generated/schemas/link';
import type { MailboxIssue } from '@service-email/generated/schemas/mailboxIssue';
import { EmptyStatePanel, FilteredHiddenBanner, Spinner } from '@ui';
import { Match, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import { canSearchEmailTab, EMAIL_TAB_LABELS } from '../constants';
import {
  blockedInbox,
  emptyStateKind,
  syncingInbox,
} from '../core/empty-state';
import { useEmailView } from '../email-view-context';
import { linkInView } from '../queries/link-in-view';
import { emailSearchScopeLabel } from '../search/email-search-scope';
import type { EmailTab } from '../types';

const EMAIL_DOCS_URL = `${DOCS_BASE}/product/email`;

function tabCopy(tab: EmailTab): { title: string; description: string } {
  return match(tab)
    .with('important', () => ({
      title: t('emailEmpty.importantTitle'),
      description: t('emailEmpty.importantDescription'),
    }))
    .with('noise', () => ({
      title: t('emailEmpty.noiseTitle'),
      description: t('emailEmpty.noiseDescription'),
    }))
    .with('favorites', () => ({
      title: t('emailEmpty.favoritesTitle'),
      description: t('emailEmpty.favoritesDescription'),
    }))
    .with('sent', () => ({
      title: t('emailEmpty.sentTitle'),
      description: t('emailEmpty.sentDescription'),
    }))
    .with('scheduled', () => ({
      title: t('emailEmpty.scheduledTitle'),
      description: t('emailEmpty.scheduledDescription'),
    }))
    .with('read-receipts', () => ({
      title: t('emailEmpty.readReceiptsTitle'),
      description: t('emailEmpty.readReceiptsDescription'),
    }))
    .with('reminders', () => ({
      title: t('emailEmpty.remindersTitle'),
      description: t('emailEmpty.remindersDescription'),
    }))
    .with('calendar', () => ({
      title: t('emailEmpty.calendarTitle'),
      description: t('emailEmpty.calendarDescription'),
    }))
    .with('drafts', () => ({
      title: t('emailEmpty.draftsTitle'),
      description: t('emailEmpty.draftsDescription'),
    }))
    .with('shared', () => ({
      title: t('emailEmpty.sharedTitle'),
      description: t('emailEmpty.sharedDescription'),
    }))
    .with('archived', () => ({
      title: t('emailEmpty.archivedTitle'),
      description: t('emailEmpty.archivedDescription'),
    }))
    .with('focus', () => ({
      title: t('emailEmpty.focusTitle'),
      description: t('emailEmpty.focusDescription', {
        count: FOCUS_WINDOW_DAYS,
      }),
    }))
    .with('spam', () => ({
      title: t('emailEmpty.spamTitle'),
      description: t('emailEmpty.spamDescription'),
    }))
    .with('trash', () => ({
      title: t('emailEmpty.trashTitle'),
      description: t('emailEmpty.trashDescription'),
    }))
    .with('all', () => ({
      title: t('emailEmpty.allTitle'),
      description: t('emailEmpty.allDescription'),
    }))
    .exhaustive();
}

const PROVIDER_FOR_OFFER = {
  gmail: 'GMAIL',
  outlook: 'OUTLOOK',
  imap: 'IMAP',
} as const;

function blockedTitle(issue: MailboxIssue): string {
  return match(issue)
    .with('credentials_unreadable', () =>
      t('emailConnect.credentialsUnreadableTitle')
    )
    .with('unknown', () => t('emailConnect.mailboxIssueTitle'))
    .exhaustive(() => t('emailConnect.mailboxIssueTitle'));
}

/** What to do about a blocked inbox; only someone who can reconnect is told to. */
function blockedDetails(issue: MailboxIssue, canReconnect: boolean): string {
  return match(issue)
    .with('credentials_unreadable', () =>
      canReconnect
        ? t('emailConnect.credentialsUnreadableDetails')
        : t('emailConnect.credentialsUnreadableAskOwner')
    )
    .with('unknown', () => blockedUnknown(canReconnect))
    .exhaustive(() => blockedUnknown(canReconnect));
}

function blockedUnknown(canReconnect: boolean): string {
  return canReconnect
    ? t('emailConnect.mailboxIssueDetails')
    : t('emailConnect.mailboxIssueAskOwner');
}

export function EmailEmptyState(props: {
  onConnect: ReturnType<typeof useAddInboxFlow>;
}) {
  const {
    state,
    parsedSearch,
    setInboxIds,
    setTab,
    filtersChanged,
    clearFilters,
  } = useEmailView();
  const emailActive = useEmailLinksStatus();
  const userId = useUserId();
  const links = useEmailLinksQuery();
  const inView = (linkId: string) => linkInView(state, linkId);
  const blocked = () =>
    queryReadyGate(links) ? blockedInbox(links.data.links, inView) : undefined;
  const syncing = () =>
    queryReadyGate(links) && syncingInbox(links.data.links, inView);
  // An IMAP password is its owner's; a delegate can reconnect only Gmail and
  // Outlook, as in Settings → Email.
  const canReconnect = (link: Link) =>
    link.provider !== 'IMAP' || link.macro_id === userId();
  const suggestion = useInboxSuggestion(() => !emailActive());
  const offer = () => {
    if (!queryReadyGate(suggestion)) return;
    return match(suggestion.data.offer)
      .with('gmail', 'outlook', 'imap', () => suggestion.data)
      .with('none', () => undefined)
      .exhaustive(() => undefined);
  };
  const connectSuggested = () => {
    const suggested = offer();
    if (!suggested) return props.onConnect();
    const provider = match(suggested.offer)
      .with('gmail', 'outlook', 'imap', (known) => PROVIDER_FOR_OFFER[known])
      .with('none', () => undefined)
      .exhaustive(() => undefined);
    if (!provider) return props.onConnect();
    return props.onConnect({ provider, emailAddress: suggested.email });
  };
  // Spam and Trash have no search; text typed on another tab stays behind.
  const searchText = () =>
    canSearchEmailTab(state.tab) ? parsedSearch().query : '';
  // A folder the search can't reach (`in:trash`), named so it isn't mistaken
  // for a search that found nothing there.
  const unsearchedFolder = () =>
    canSearchEmailTab(state.tab) ? parsedSearch().unsearched : undefined;
  const searchedView = () => {
    const scope = parsedSearch().scope;
    return scope ? emailSearchScopeLabel(scope) : undefined;
  };
  const kind = () =>
    emptyStateKind({
      emailActive: emailActive(),
      noInboxesSelected: state.inboxIds?.length === 0,
      unsearchedFolder: !!unsearchedFolder(),
      search: !!searchText(),
      filtersChanged: filtersChanged(),
      blocked: !!blocked(),
      syncing: syncing(),
    });

  // These states fill the list pane, which is narrow beside the reading pane,
  // so they center in it instead of hugging the sidebar.
  return (
    <Switch>
      <Match when={kind() === 'connect'}>
        <EmptyStatePanel
          centered
          graphic={EmptyStateEmailGraphic}
          title={
            offer()
              ? t('emailConnect.connectSuggestedAddress', {
                  email: offer()?.email ?? '',
                })
              : t('emailConnect.connectYourEmail')
          }
          titleClass={offer() ? 'ph-no-capture' : undefined}
          description={
            offer()
              ? t('emailConnect.suggestedInboxDescription')
              : t('emailConnect.connectInboxDescription')
          }
          primaryAction={{
            label: t('emailConnect.connectEmail'),
            onClick: () => fireAndForget(connectSuggested(), 'add-inbox'),
          }}
          secondaryAction={
            offer()
              ? {
                  label: t('emailConnect.differentAccount'),
                  onClick: () => fireAndForget(props.onConnect(), 'add-inbox'),
                }
              : undefined
          }
          documentationUrl={EMAIL_DOCS_URL}
        />
      </Match>

      <Match when={kind() === 'no-inboxes'}>
        <EmptyStatePanel
          centered
          graphic={EmptyStateInboxTrayGraphic}
          title={t('emailEmpty.noInboxesSelected')}
          description={t('emailEmpty.noInboxesSelectedDescription')}
          primaryAction={{
            label: t('emailEmpty.showAllInboxes'),
            onClick: () => setInboxIds(undefined),
          }}
        />
      </Match>

      <Match when={kind() === 'unsearched' && unsearchedFolder()}>
        {(folder) => (
          <EmptyStatePanel
            centered
            graphic={EmptyStateNoSearchMatchGraphic}
            title={t('emailEmpty.searchDoesNotReach', {
              folder: EMAIL_TAB_LABELS[folder()],
            })}
            primaryAction={{
              label: t('emailEmpty.openFolder', {
                folder: EMAIL_TAB_LABELS[folder()],
              }),
              onClick: () => setTab(folder()),
            }}
            documentationUrl={`${DOCS_BASE}/product/search`}
          />
        )}
      </Match>

      <Match when={kind() === 'search' && searchText()}>
        {(search) => (
          <EmptyStatePanel
            centered
            graphic={EmptyStateNoSearchMatchGraphic}
            title={
              searchedView()
                ? t('emailEmpty.noResultsIn', {
                    search: search(),
                    view: searchedView() ?? '',
                  })
                : t('emailEmpty.noResults', { search: search() })
            }
            description={
              searchedView()
                ? t('emailEmpty.noResultsInDescription')
                : t('emailEmpty.noResultsDescription')
            }
            documentationUrl={`${DOCS_BASE}/product/search`}
          />
        )}
      </Match>

      <Match when={kind() === 'filters'}>
        <EmptyStatePanel
          centered
          graphic={EmptyStateNoFilterMatchGraphic}
          title={t('emailEmpty.noFilterMatches')}
          description={t('emailEmpty.noFilterMatchesDescription')}
        >
          <FilteredHiddenBanner
            hasHiddenItems={false}
            onClearFilters={clearFilters}
          />
        </EmptyStatePanel>
      </Match>

      <Match when={kind() === 'blocked' && blocked()}>
        {(inbox) => (
          <div class="h-full w-full" role="status" aria-live="polite">
            <EmptyStatePanel
              centered
              graphic={EmptyStateInboxTrayGraphic}
              title={blockedTitle(inbox().issue)}
              description={blockedDetails(
                inbox().issue,
                canReconnect(inbox().link)
              )}
              primaryAction={
                canReconnect(inbox().link)
                  ? {
                      label: t('emailConnect.reconnect'),
                      onClick: () =>
                        fireAndForget(
                          props.onConnect({
                            scopes: reconnectScopes(inbox().link),
                            provider: inbox().link.provider,
                            reconnectLinkId: inbox().link.id,
                            emailAddress: inbox().link.email_address,
                          }),
                          'add-inbox'
                        ),
                    }
                  : undefined
              }
            />
          </div>
        )}
      </Match>

      <Match when={kind() === 'syncing'}>
        <div class="h-full w-full" role="status" aria-live="polite">
          <EmptyStatePanel
            centered
            graphic={EmptyStateInboxTrayGraphic}
            title={t('emailConnect.syncingInbox')}
            description={t('emailConnect.syncingInboxDescription')}
          >
            <div class="flex justify-center">
              <Spinner decorative />
            </div>
          </EmptyStatePanel>
        </div>
      </Match>

      <Match when={kind() === 'tab' && tabCopy(state.tab)}>
        {(copy) => (
          <EmptyStatePanel
            centered
            graphic={EmptyStateInboxTrayGraphic}
            title={copy().title}
            description={copy().description}
            primaryAction={
              state.tab === 'focus'
                ? {
                    label: t('emailEmpty.seeRestOfInbox'),
                    onClick: () => setTab('important'),
                  }
                : undefined
            }
            documentationUrl={EMAIL_DOCS_URL}
          />
        )}
      </Match>
    </Switch>
  );
}
