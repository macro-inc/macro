import { ListFilterDropdown } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { SidePanel } from '@components/app/side-panel';
import { AgentSessionMentionLabel } from '@core/component/LexicalMarkdown/component/decorator/AgentSessionMentionLabel';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import PlusIcon from '@icon/system/regular/plus.svg';
import XIcon from '@icon/system/regular/x.svg';
import { useAgentSessionMentionPreview } from '@queries/agent-session/mentions';
import {
  useAgentSessionPullRequestsQuery,
  useLinkAgentSessionPullRequestMutation,
  usePullRequestAgentSessionsQuery,
  useUnlinkAgentSessionPullRequestMutation,
} from '@queries/agent-session/pull-requests';
import { useQuickAccessAgentSessionsQuery } from '@queries/soup/quick-access-agent-sessions';
import { Button, Dropdown, Tooltip } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { For, type JSX, Match, Show, Switch } from 'solid-js';
import { useOpenFromSidePanel } from './open-from-side-panel';

const pullRequestKey = (url: string) =>
  url.replace(/^https:\/\/github\.com\//i, '').toLowerCase();

/** An agent session's name, or why it can't be shown. */
export function useAgentSessionLabel(sessionId: () => string) {
  const preview = useAgentSessionMentionPreview(sessionId, () => true);
  const session = () => {
    const current = preview.isSuccess ? preview.data : undefined;
    return current?.access === 'access' ? current.data : undefined;
  };
  const label = () => {
    const current = preview.isSuccess ? preview.data : undefined;
    if (current?.access === 'no_access') return t('prPage.privateAgentSession');
    if (current?.access === 'does_not_exist')
      return t('prPage.deletedAgentSession');
    return session()?.name || t('prPage.agentSession');
  };
  return { session, label };
}

function LinkedSessionRow(props: {
  sessionId: string;
  url: string;
  onOpen?: () => void;
}) {
  const open = useOpenFromSidePanel();
  const { session, label } = useAgentSessionLabel(() => props.sessionId);
  const links = useAgentSessionPullRequestsQuery(() => props.sessionId);
  const unlink = useUnlinkAgentSessionPullRequestMutation();
  // The pull request the session's agent opened cannot be unlinked.
  const linkedByPerson = () =>
    links.isSuccess &&
    links.data.some(
      (link) =>
        link.source === 'user' &&
        link.githubKey.toLowerCase() === pullRequestKey(props.url)
    );

  return (
    <div class="flex min-h-[30px] touch:min-h-11 min-w-0 items-center gap-2">
      <Tooltip label={label()} class="min-w-0 flex-1">
        <button
          type="button"
          class="w-full min-w-0 truncate text-left disabled:text-ink-placeholder"
          disabled={!session()}
          onClick={(event) => {
            props.onOpen?.();
            open({ type: 'agent', id: props.sessionId }, event.shiftKey);
          }}
        >
          <AgentSessionMentionLabel
            label={label()}
            harness={session()?.harness}
            botId={session()?.botId}
          />
        </button>
      </Tooltip>
      <Show when={linkedByPerson()}>
        <Button
          aria-label={t('prPage.unlinkAgentSession', { name: label() })}
          tooltip={t('prPage.unlinkAgentSession', { name: label() })}
          variant="ghost"
          size="icon-xs"
          class="ml-auto"
          disabled={unlink.isPending}
          onClick={() =>
            unlink.mutate(
              { sessionId: props.sessionId, url: props.url },
              {
                onError: () =>
                  toast.failure(t('prPage.unlinkAgentSessionError')),
              }
            )
          }
        >
          <XIcon class="size-3 touch:size-6 shrink-0 pointer-events-none" />
        </Button>
      </Show>
    </div>
  );
}

function LinkSessionPicker(props: {
  url: string;
  linkedSessionIds: readonly string[];
  iconOnly?: boolean;
}) {
  const sessions = useQuickAccessAgentSessionsQuery();
  const link = useLinkAgentSessionPullRequestMutation();
  const options = () =>
    sessions
      .sessions()
      .filter((session) => !props.linkedSessionIds.includes(session.id))
      .map((session) => ({
        id: session.id,
        label: session.name || t('prPage.agentSession'),
      }));

  return (
    <ListFilterDropdown
      label={t('prPage.linkAgentSession')}
      customTrigger={
        <Dropdown.Trigger
          aria-label={t('prPage.linkAgentSession')}
          tooltip={t('prPage.linkAgentSession')}
          variant={props.iconOnly ? 'ghost' : 'secondary'}
          size={props.iconOnly ? 'icon-xs' : 'md'}
          disabled={link.isPending}
        >
          <PlusIcon class="size-3 touch:size-6 shrink-0 pointer-events-none" />
          <Show when={!props.iconOnly}>{t('prPage.linkSession')}</Show>
        </Dropdown.Trigger>
      }
      groups={[
        {
          id: 'session',
          label: t('prPage.sessions'),
          options: options(),
          searchPlaceholder: t('prPage.searchAgentSessions'),
        },
      ]}
      isSelected={(_group, id) => props.linkedSessionIds.includes(id)}
      onSelectionChange={(_group, sessionId, selected) => {
        if (!selected || link.isPending) return;
        link.mutate(
          { sessionId, url: props.url },
          {
            onError: () => toast.failure(t('prPage.linkAgentSessionError')),
          }
        );
      }}
    />
  );
}

/** Heading-free live content for both legacy and redesigned Details surfaces. */
export function PrAgentSessionsContent(props: {
  url?: string;
  prStatus: 'pending' | 'error' | 'success';
  onOpen?: () => void;
  children: (headerAction: JSX.Element, content: JSX.Element) => JSX.Element;
}) {
  const sessions = usePullRequestAgentSessionsQuery(() => props.url);
  usePending('pr.linked-sessions', () => !!props.url && sessions.isPending);
  const sessionIds = () => (sessions.isSuccess ? sessions.data : []);

  const content = () => (
    <Switch>
      <Match when={props.prStatus === 'error'}>
        <div class="text-ink-placeholder">{t('prPage.prDetailsLoadError')}</div>
      </Match>
      <Match when={!props.url}>
        <Show
          when={props.prStatus !== 'pending'}
          fallback={
            <Skeleton.List label={t('prPage.loadingAgentSessions')} count={2} />
          }
        >
          <div class="text-ink-placeholder">{t('prPage.prUrlUnavailable')}</div>
        </Show>
      </Match>
      <Match when={sessions.isPending}>
        <Skeleton.List label={t('prPage.loadingAgentSessions')} count={2} />
      </Match>
      <Match when={sessions.isError}>
        <div class="text-ink-placeholder">
          {t('prPage.agentSessionsLoadError')}
        </div>
        <Button
          variant="ghost"
          size="xs"
          onClick={() => fireAndForget(sessions.refetch(), 'pr-side-panel')}
        >
          {t('prPage.retry')}
        </Button>
      </Match>
      <Match when={sessions.isSuccess && props.url}>
        {(url) => (
          <div class="flex flex-col gap-1 text-xs">
            <Show
              when={sessionIds().length > 0}
              fallback={
                <div class="flex flex-col items-start gap-2 py-1">
                  <div class="space-y-1">
                    <p class="text-xs font-medium text-ink">
                      {t('prPage.agentSessionsEmptyTitle')}
                    </p>
                    <p class="text-xs text-ink-muted">
                      {t('prPage.agentSessionsEmptyDescription')}
                    </p>
                  </div>
                  <LinkSessionPicker
                    url={url()}
                    linkedSessionIds={sessionIds()}
                  />
                </div>
              }
            >
              <For each={sessionIds()}>
                {(sessionId) => (
                  <LinkedSessionRow
                    sessionId={sessionId}
                    url={url()}
                    onOpen={props.onOpen}
                  />
                )}
              </For>
            </Show>
          </div>
        )}
      </Match>
    </Switch>
  );
  const headerAction = () => (
    <Show when={sessions.isSuccess && sessionIds().length > 0 && props.url}>
      {(url) => (
        <LinkSessionPicker
          url={url()}
          linkedSessionIds={sessionIds()}
          iconOnly
        />
      )}
    </Show>
  );
  return props.children(headerAction(), content());
}

/** Legacy side panel keeps its section chrome and the original content. */
export function PrAgentSessionsSection(props: {
  url?: string;
  prStatus: 'pending' | 'error' | 'success';
}) {
  return (
    <SidePanel.Section
      id="pr-agent-sessions"
      title={t('prPage.sessions')}
      order={30}
      render={(layout) => (
        <PrAgentSessionsContent {...props}>
          {(headerAction, content) => layout(() => content, headerAction)}
        </PrAgentSessionsContent>
      )}
    />
  );
}
