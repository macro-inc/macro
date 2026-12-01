import { createAgentRequestSource } from '@app/features/passwords/queries/agent-requests';
import {
  createPasswordSource,
  passwordItemsQueryOptions,
} from '@app/features/passwords/queries/source';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { enablePasswords } from '@core/constant/featureFlags';
import { channelMemberIds, useChannelDirectory } from '@core/context/channels';
import HashIcon from '@icon/system/regular/hash.svg';
import KeyIcon from '@icon/system/regular/key.svg';
import { isCurrentQueryAccount } from '@queries/auth/account-scope';
import { useQueryAccount } from '@queries/auth/use-query-account';
import { useCurrentTeamQuery } from '@queries/team/teams';
import type { TeamAgent } from '@service-auth/team-agents';
import type { PasswordAgentAccessRequestState } from '@service-storage/generated/schemas/passwordAgentAccessRequestState';
import { useQuery } from '@tanstack/solid-query';
import { Button, Dropdown } from '@ui';
import { createMemo, For, type JSX, onCleanup, Show } from 'solid-js';
import { createAgentAccess } from '../../primitives/agent-access';
import {
  PaneError,
  PaneHeading,
  PaneLoading,
  PaneMessage,
} from './pane-states';

/**
 * What the teammate can reach: passwords it waits for or holds, which the
 * viewer can approve, deny or revoke, and the channels it is in.
 */
export function AccessPane(props: { agent: TeamAgent }) {
  const passwordsFlag = useFeatureFlag(enablePasswords);
  const team = useCurrentTeamQuery();
  const account = useQueryAccount();
  const scope = createMemo(
    () => {
      const viewer = account();
      const teamId = team.isPending ? undefined : team.data?.team.id;
      return viewer && teamId
        ? {
            account: viewer,
            teamId,
            // The vault's own key, so both read one cache of the team's items.
            key: `${viewer.userId}:${viewer.session}:${teamId}`,
          }
        : undefined;
    },
    undefined,
    { equals: (previous, next) => previous?.key === next?.key }
  );

  return (
    <div
      data-teammate-access
      class="flex min-h-0 flex-1 flex-col overflow-y-auto pb-4"
    >
      <Show when={passwordsFlag().enabled}>
        <Show when={scope()} keyed fallback={<PaneLoading rows={2} />}>
          {(current) => {
            const viewer = new AbortController();
            onCleanup(() => viewer.abort());
            const sourceScope = {
              isCurrent: () => isCurrentQueryAccount(current.account),
              signal: viewer.signal,
            };
            return (
              <PasswordAccess
                agent={props.agent}
                scopeKey={current.key}
                agentRequests={createAgentRequestSource(
                  current.teamId,
                  sourceScope
                )}
                passwords={createPasswordSource(current.teamId, sourceScope)}
              />
            );
          }}
        </Show>
      </Show>
      <TeammateChannels agent={props.agent} />
    </div>
  );
}

function PasswordAccess(props: {
  agent: TeamAgent;
  scopeKey: string;
  agentRequests: ReturnType<typeof createAgentRequestSource>;
  passwords: ReturnType<typeof createPasswordSource>;
}) {
  const access = createAgentAccess({
    source: props.agentRequests,
    scopeKey: props.scopeKey,
    agentAccountId: () => props.agent.userId,
  });
  const items = useQuery(() =>
    passwordItemsQueryOptions(props.scopeKey, props.passwords)
  );
  const itemName = (itemId: string) => {
    const loaded = items.isSuccess ? items.data : [];
    return (
      loaded.find((item) => item.id === itemId)?.name ??
      t('teammateSidebar.passwordItem')
    );
  };

  return (
    <>
      <PaneHeading
        title={t('teammateSidebar.passwords')}
        detail={
          <Show when={access.pending().length > 0}>
            {t('teammateSidebar.waitingCount', {
              count: access.pending().length,
            })}
          </Show>
        }
      />
      <Show when={access.stale()}>
        <p role="status" class="px-4 pb-2 text-xs text-ink-muted">
          {t('passwords.agentStale')}
        </p>
      </Show>
      <Show when={access.failed()}>
        <p role="alert" class="px-4 pb-2 text-xs text-failure-ink">
          {t('passwords.agentActionFailed')}
        </p>
      </Show>
      <Show when={!access.isPending()} fallback={<PaneLoading rows={2} />}>
        <Show
          when={!access.error()}
          fallback={
            <PaneError
              title={t('teammateSidebar.accessFailed')}
              onRetry={access.retry}
            />
          }
        >
          <Show
            when={access.pending().length + access.held().length > 0}
            fallback={
              <p class="px-4 pb-2 text-sm text-ink-muted">
                {t('teammateSidebar.passwordsEmpty', {
                  name: props.agent.name,
                })}
              </p>
            }
          >
            <ul class="flex flex-col px-2">
              <For each={access.pending()}>
                {(state) => (
                  <AccessRow
                    name={itemName(state.itemId)}
                    detail={t(
                      state.permission === 'edit'
                        ? 'teammateSidebar.wantsEdit'
                        : 'teammateSidebar.wantsView'
                    )}
                    attention
                  >
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={access.busy()}
                      onClick={() => access.resolve(state, 'view')}
                    >
                      {t('passwords.agentAllowView')}
                    </Button>
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={access.busy()}
                      onClick={() => access.resolve(state, 'edit')}
                    >
                      {t('passwords.agentAllowEdit')}
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      disabled={access.busy()}
                      onClick={() => access.resolve(state, 'deny')}
                    >
                      {t('passwords.agentDeny')}
                    </Button>
                  </AccessRow>
                )}
              </For>
              <For each={access.held()}>
                {(state) => (
                  <AccessRow
                    name={itemName(state.itemId)}
                    detail={heldDetail(state)}
                  >
                    <RevokeMenu
                      state={state}
                      name={itemName(state.itemId)}
                      busy={access.busy()}
                      onRevoke={access.revoke}
                    />
                  </AccessRow>
                )}
              </For>
            </ul>
          </Show>
        </Show>
      </Show>
    </>
  );
}

function heldDetail(state: PasswordAgentAccessRequestState): string {
  if (state.access.useBasis === 'creator_grant')
    return t('teammateSidebar.createdIt');
  return state.access.canUpdate
    ? t('teammateSidebar.canEdit')
    : t('teammateSidebar.canView');
}

function AccessRow(props: {
  name: string;
  detail: string;
  attention?: boolean;
  children: JSX.Element;
}) {
  return (
    <li class="flex min-h-10 flex-wrap items-center gap-x-2 gap-y-1 rounded-lg px-2 py-1.5 touch:min-h-11">
      <KeyIcon class="size-4 shrink-0 text-ink-muted" />
      <span class="flex min-w-0 flex-1 flex-col">
        <span class="truncate text-sm text-ink">{props.name}</span>
        <span
          class="truncate text-xs"
          classList={{
            'text-accent-ink': props.attention,
            'text-ink-muted': !props.attention,
          }}
        >
          {props.detail}
        </span>
      </span>
      <span class="ml-auto flex shrink-0 flex-wrap items-center justify-end gap-1">
        {props.children}
      </span>
    </li>
  );
}

function RevokeMenu(props: {
  state: PasswordAgentAccessRequestState;
  name: string;
  busy: boolean;
  onRevoke: (
    state: PasswordAgentAccessRequestState,
    scope: 'approval' | 'grant_and_approval'
  ) => void;
}) {
  return (
    <Dropdown placement="bottom-end">
      <Dropdown.Trigger
        variant="ghost"
        size="sm"
        disabled={props.busy}
        aria-label={t('teammateSidebar.revokeItem', { name: props.name })}
      >
        {t('passwords.revoke')}
      </Dropdown.Trigger>
      <Dropdown.Content>
        <Show when={props.state.access.useBasis === 'approved_grant'}>
          <Dropdown.Item
            onSelect={() => props.onRevoke(props.state, 'approval')}
          >
            {t('passwords.agentRevokeApproval')}
          </Dropdown.Item>
        </Show>
        <Dropdown.Item
          onSelect={() => props.onRevoke(props.state, 'grant_and_approval')}
        >
          {t('passwords.agentRevokeGrant')}
        </Dropdown.Item>
      </Dropdown.Content>
    </Dropdown>
  );
}

/** Conversations other than DMs the viewer can see the teammate in. */
function TeammateChannels(props: { agent: TeamAgent }) {
  const directory = useChannelDirectory();
  const layout = useSplitLayout();
  const channels = () =>
    directory
      .channels()
      .filter(
        (channel) =>
          channel.channelType !== 'direct_message' &&
          channelMemberIds(channel).includes(props.agent.userId)
      );

  return (
    <>
      <PaneHeading title={t('teammateSidebar.channels')} />
      <Show
        when={channels().length > 0}
        fallback={
          <Show when={directory.complete()} fallback={<PaneLoading rows={2} />}>
            <PaneMessage
              title={t('teammateSidebar.channelsEmpty', {
                name: props.agent.name,
              })}
            />
          </Show>
        }
      >
        <ul class="flex flex-col px-2">
          <For each={channels()}>
            {(channel) => (
              <li>
                <button
                  type="button"
                  data-press-surface
                  class="flex min-h-8 w-full min-w-0 items-center gap-2 rounded-lg px-2 text-left text-sm text-ink outline-none not-touch:hover:bg-hover focus-visible:outline-2 focus-visible:outline-accent touch:min-h-11"
                  onClick={() =>
                    layout.openWithSplit({ type: 'channel', id: channel.id })
                  }
                >
                  <HashIcon class="size-4 shrink-0 text-ink-muted" />
                  <span class="min-w-0 truncate">
                    {channel.name ?? t('teammateSidebar.untitledChannel')}
                  </span>
                </button>
              </li>
            )}
          </For>
        </ul>
      </Show>
    </>
  );
}
