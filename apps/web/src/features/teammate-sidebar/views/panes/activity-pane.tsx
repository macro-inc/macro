import { formatLocale, t } from '@app/lib/i18n';
import { TraceFlow, useFlow, usePending } from '@app/observability/flow';
import {
  StaticMarkdown,
  StaticMarkdownContext,
} from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { unifiedListMarkdownTheme } from '@core/component/LexicalMarkdown/theme';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  useRequestRevertMutation,
  useTeammateWorkLogQuery,
} from '@queries/team-agents/work-log';
import type { TeamAgent } from '@service-auth/team-agents';
import { Button, cn, Item } from '@ui';
import {
  createEffect,
  createMemo,
  For,
  Match,
  on,
  Show,
  Switch,
} from 'solid-js';
import { match } from 'ts-pattern';
import {
  type ActivityGroup,
  type ActivityLine,
  type ActivityTone,
  groupActivity,
  parseActivity,
} from '../../core/activity';
import { PaneError, PaneLoading, PaneMessage } from './pane-states';

/** Failing tests listed under a tests line before the rest are counted. */
const NOTES_SHOWN = 5;

/** Entity kinds a link can open as a Macro mention. */
function mentionBlock(entityType: string): string | undefined {
  return match(entityType.toLowerCase())
    .with('document', () => 'md')
    .with('task', () => 'task')
    .with('channel', () => 'channel')
    .with('email', 'email_thread', 'thread', () => 'email')
    .otherwise(() => undefined);
}

function Mention(props: { id: string; block: string }) {
  return (
    <StaticMarkdown
      markdown={`<m-document-mention>${JSON.stringify({
        documentId: props.id,
        documentName: '',
        blockName: props.block,
        blockParams: {},
      })}</m-document-mention>`}
      theme={unifiedListMarkdownTheme}
      singleLine
    />
  );
}

function formatTime(at: string): string {
  return new Intl.DateTimeFormat(formatLocale(), {
    hour: 'numeric',
    minute: '2-digit',
  }).format(new Date(at));
}

function formatDay(day: string): string {
  return new Intl.DateTimeFormat(formatLocale(), {
    weekday: 'short',
    month: 'short',
    day: 'numeric',
  }).format(new Date(`${day}T12:00:00`));
}

function ToneDot(props: { tone: ActivityTone }) {
  return (
    <span
      aria-hidden="true"
      data-activity-tone={props.tone}
      class={cn(
        'size-2 shrink-0 rounded-full',
        match(props.tone)
          .with('done', () => 'bg-success')
          .with('failed', () => 'bg-failure')
          .with('waiting', () => 'bg-accent')
          .with('neutral', () => 'bg-ink-extra-muted')
          .exhaustive()
      )}
    />
  );
}

/**
 * The teammate's journal: one card per task it worked on, outcome first,
 * with links to what it touched, and its own changes (which its owner can
 * revert) and other lines by day. Reads the harness's work log.
 */
export function ActivityPane(props: { agent: TeamAgent }) {
  return (
    <TraceFlow
      name="teammate.activity"
      attributes={{ 'team_agent.user_id': props.agent.userId }}
    >
      <ActivityList agent={props.agent} />
    </TraceFlow>
  );
}

function ActivityList(props: { agent: TeamAgent }) {
  const flow = useFlow();
  const viewerId = useUserId();
  const log = useTeammateWorkLogQuery(() => props.agent.userId);
  usePending('teammate.activity.first_page', () => log.isPending);

  const parsed = createMemo(() =>
    parseActivity(
      log.isPending
        ? []
        : (log.data?.pages ?? []).flatMap((page) => page.entries)
    )
  );
  const groups = createMemo(() => groupActivity(parsed().lines));
  // A newer harness can send kinds this build can't show: never silently.
  createEffect(
    on(
      () => parsed().skippedKinds.join(','),
      () => {
        for (const kind of parsed().skippedKinds)
          flow.span.event('teammate.activity.skipped_kind', { kind });
      }
    )
  );
  // A known row whose detail doesn't parse shows its summary alone: say so.
  createEffect(
    on(
      () =>
        parsed()
          .unreadDetails.map((row) => row.id)
          .join(','),
      () => {
        for (const row of parsed().unreadDetails)
          flow.span.event('teammate.activity.unread_detail', {
            kind: row.kind,
            'work_log.id': row.id,
          });
      }
    )
  );
  const isOwner = () => (props.agent.createdBy ?? undefined) === viewerId();

  return (
    <div data-teammate-activity class="flex min-h-0 flex-1 flex-col">
      <Switch>
        <Match when={log.isPending}>
          <PaneLoading rows={5} />
        </Match>
        <Match when={log.isError && groups().length === 0}>
          <PaneError
            title={t('teammateSidebar.activityFailed')}
            onRetry={() =>
              fireAndForget(log.refetch(), 'teammate.activity.retry')
            }
          />
        </Match>
        <Match when={groups().length === 0}>
          <PaneMessage
            title={t('teammateSidebar.activityEmpty')}
            description={t('teammateSidebar.activityEmptyDescription', {
              name: props.agent.name,
            })}
          />
        </Match>
        <Match when={groups().length > 0}>
          <StaticMarkdownContext>
            <ol
              aria-label={t('teammateSidebar.activity')}
              class="flex flex-col gap-4 px-4 py-3"
            >
              <For each={groups()}>
                {(group) => (
                  <ActivityCard
                    group={group}
                    agent={props.agent}
                    canRevert={isOwner()}
                  />
                )}
              </For>
            </ol>
            <Show when={log.hasNextPage}>
              <div class="flex items-center gap-3 px-4 pb-4">
                <Button
                  size="sm"
                  variant="ghost"
                  loading={log.isFetchingNextPage}
                  onClick={() =>
                    fireAndForget(log.fetchNextPage(), 'teammate.activity.more')
                  }
                >
                  {t('teammateSidebar.activityMore')}
                </Button>
                <Show when={log.isFetchNextPageError}>
                  <span role="alert" class="text-xs text-failure-ink">
                    {t('teammateSidebar.activityMoreFailed')}
                  </span>
                </Show>
              </div>
            </Show>
          </StaticMarkdownContext>
        </Match>
      </Switch>
    </div>
  );
}

function ActivityCard(props: {
  group: ActivityGroup;
  agent: TeamAgent;
  canRevert: boolean;
}) {
  return (
    <li data-activity-card={props.group.kind} class="flex flex-col gap-2">
      <div class="min-w-0 text-xs font-medium text-ink-muted">
        {match(props.group)
          .with({ kind: 'task' }, (group) => (
            <Mention id={group.taskId} block="task" />
          ))
          .with({ kind: 'day' }, (group) => formatDay(group.day))
          .exhaustive()}
      </div>
      <ul class="flex flex-col">
        <For each={props.group.lines}>
          {(line) => (
            <ActivityRow
              line={line}
              agent={props.agent}
              canRevert={props.canRevert}
            />
          )}
        </For>
      </ul>
    </li>
  );
}

function ActivityRow(props: {
  line: ActivityLine;
  agent: TeamAgent;
  canRevert: boolean;
}) {
  const flow = useFlow();
  const revert = useRequestRevertMutation();
  const askRevert = () =>
    fireAndForget(
      flow.task('teammate.activity.revert', (span) => {
        span.setAttr('work_log.id', props.line.id);
        return revert.mutateAsync({
          agentUserId: props.agent.userId,
          selfChangeId: props.line.id,
        });
      }),
      'teammate.activity.revert'
    );
  const links = () =>
    props.line.links.flatMap((link) => {
      const block = mentionBlock(link.entityType);
      return block ? [{ id: link.entityId, block }] : [];
    });

  return (
    <li data-activity-line={props.line.kind}>
      <Item size="sm" class="items-start px-0">
        <Item.Icon>
          <ToneDot tone={props.line.tone} />
        </Item.Icon>
        <Item.Content class="gap-1">
          <div class="flex min-w-0 items-baseline gap-2">
            <Item.Title class="min-w-0 flex-1 font-normal wrap-anywhere">
              {props.line.summary}
            </Item.Title>
            <span class="shrink-0 text-xs text-ink-muted tabular-nums">
              {formatTime(props.line.at)}
            </span>
          </div>
          <Show when={props.line.files.length > 0}>
            <Item.Description class="truncate text-xs">
              {props.line.files.join(', ')}
            </Item.Description>
          </Show>
          <Show when={props.line.notes.length > 0}>
            <ul class="flex flex-col text-xs text-ink-muted">
              <For each={props.line.notes.slice(0, NOTES_SHOWN)}>
                {(note) => <li class="truncate">{note}</li>}
              </For>
              <Show when={props.line.notes.length > NOTES_SHOWN}>
                <li>
                  {t('teammateSidebar.activityMoreNotes', {
                    count: props.line.notes.length - NOTES_SHOWN,
                  })}
                </li>
              </Show>
            </ul>
          </Show>
          <Show when={links().length > 0}>
            <div class="flex min-w-0 flex-wrap gap-1">
              <For each={links()}>
                {(link) => <Mention id={link.id} block={link.block} />}
              </For>
            </div>
          </Show>
          <Show when={props.line.kind === 'selfChange'}>
            <Switch>
              <Match when={props.line.revertAsked || revert.isSuccess}>
                <Item.Description class="text-xs">
                  {t('teammateSidebar.revertAsked')}
                </Item.Description>
              </Match>
              <Match when={props.canRevert}>
                <div>
                  <Button
                    size="xs"
                    variant="secondary"
                    loading={revert.isPending}
                    onClick={askRevert}
                  >
                    {t('teammateSidebar.revert')}
                  </Button>
                </div>
              </Match>
            </Switch>
            <Show when={revert.isError}>
              <span role="alert" class="text-xs text-failure-ink">
                {t('teammateSidebar.revertFailed')}
              </span>
            </Show>
          </Show>
        </Item.Content>
      </Item>
    </li>
  );
}
