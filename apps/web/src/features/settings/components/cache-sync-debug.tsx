import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableStreamedCacheSync } from '@core/constant/featureFlags';
import type { SyncPass } from '@graphql-cache/sync-protocol';
import type { PagedSyncReason } from '@queries/soup/sync/policy';
import {
  type SyncDebugActivity,
  type SyncDebugLane,
  type SyncDebugPass,
  type SyncDebugState,
  type SyncDebugStream,
  syncDebug,
} from '@queries/soup/sync/sync-debug';
import { Badge, type BadgeVariant, cn } from '@ui';
import { createSignal, For, Match, onCleanup, Show, Switch } from 'solid-js';
import { SettingsCard, SettingsRow, SettingsSection } from '../primitives';

function formatDuration(ms: number): string {
  if (ms < 1_000) return `${Math.max(0, Math.round(ms))} ms`;
  const seconds = ms / 1_000;
  if (seconds < 60) return `${seconds.toFixed(1)} s`;
  const minutes = Math.floor(seconds / 60);
  return `${minutes} m ${Math.floor(seconds % 60)} s`;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

const formatTime = (at: number) => new Date(at).toLocaleTimeString();

function pagedReasonText(reason: PagedSyncReason): string {
  switch (reason.fallback) {
    case 'flag_off':
      return 'the streamed sync flag is off';
    case 'host_unsupported':
      return 'this cache host cannot stream';
    case 'server_refused':
      return `the server refused the stream (${reason.status})`;
    case 'repeated_stops':
      return 'the sync stopped 3 times in a row';
    case 'busy_too_long':
      return 'the server stayed busy for over 5 minutes';
    case 'defect':
      return "the streamed sync's own code failed";
  }
}

const PASS_NAMES: Record<SyncPass, string> = {
  first: 'First pass',
  second: 'Second pass',
};

function activityText(activity: SyncDebugActivity, now: number): string {
  const since = formatDuration(now - activity.since);
  if (activity.kind === 'stream') {
    const pass = PASS_NAMES[activity.pass].toLowerCase();
    return `Stream #${activity.index} (${pass}) running for ${since}`;
  }
  const left =
    activity.until === undefined
      ? ''
      : `, ${formatDuration(Math.max(0, activity.until - now))} left`;
  switch (activity.wait) {
    case 'busy':
      return `Server busy (${activity.status ?? 'busy'}): waiting its Retry-After${left}`;
    case 'retry':
      return `Stream failed: backing off before the retry${left}`;
    case 'lane_retry':
      return `A lane failed: pausing before re-running it${left}`;
    case 'pause':
      return `Pausing between second-pass streams${left}`;
    case 'resume':
      return `Stopped after retries: waiting for online, foreground or the timer${left} (waiting ${since})`;
  }
}

function overallStatus(state: SyncDebugState): {
  label: string;
  variant: BadgeVariant;
} {
  if (state.syncedAt !== undefined)
    return { label: 'All data synced', variant: 'success' };
  if (state.interruptedAt !== undefined)
    return { label: 'Stopped in this tab', variant: 'outline' };
  if (state.paged?.ended?.outcome === 'failed')
    return { label: 'Paging failed', variant: 'outline' };
  if (state.paged) return { label: 'Paging', variant: 'secondary' };
  return { label: 'Syncing', variant: 'accent' };
}

function statusDescription(state: SyncDebugState): string {
  const started = `Started ${formatTime(state.startedAt)}`;
  if (state.syncedAt !== undefined) {
    const took = formatDuration(state.syncedAt - state.startedAt);
    return `${started}; synced in ${took}, at ${formatTime(state.syncedAt)}.`;
  }
  if (state.interruptedAt !== undefined) {
    return `${started}; stopped at ${formatTime(state.interruptedAt)}: a restart, or another tab took over the sync.`;
  }
  return `${started}.`;
}

function LaneStatusBadge(props: { lane: SyncDebugLane }) {
  return (
    <Switch>
      <Match when={props.lane.status === 'done'}>
        <Badge size="xs" variant="success">
          Done
        </Badge>
      </Match>
      <Match when={props.lane.status === 'failed'}>
        <Badge size="xs" variant="outline" class="text-failure">
          Failed
        </Badge>
      </Match>
      <Match when={props.lane.status === 'skipped'}>
        <Badge size="xs" variant="outline" class="text-alert-ink">
          Skipped
        </Badge>
      </Match>
      <Match when={props.lane.status === 'pending'}>
        <Badge size="xs" variant="secondary">
          Pending
        </Badge>
      </Match>
    </Switch>
  );
}

function LaneRow(props: { lane: SyncDebugLane }) {
  return (
    <div class="flex flex-col gap-1 px-4 py-2.5">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <span class="min-w-0 break-all font-mono text-sm text-ink">
          {props.lane.id}
        </span>
        <LaneStatusBadge lane={props.lane} />
      </div>
      <div class="text-xs text-ink-muted tabular-nums">
        {props.lane.pages} pages · {props.lane.items} items · write{' '}
        {formatDuration(props.lane.writeMs)}
        <Show when={props.lane.failures > 0}>
          {' '}
          · {props.lane.failures} failures
        </Show>
      </div>
      <Show when={props.lane.status !== 'done' && props.lane.error}>
        {(error) => (
          <div class="break-words text-xs text-failure">{error()}</div>
        )}
      </Show>
    </div>
  );
}

function passSummary(pass: SyncDebugPass): string {
  const done = pass.lanes.filter((lane) => lane.status === 'done').length;
  const known = pass.planKnown ? '' : ' reported so far';
  const lanes = `${done} of ${pass.lanes.length} lanes${known} done`;
  const state =
    pass.ended === undefined
      ? 'running'
      : pass.ended.outcome === 'complete'
        ? `complete at ${formatTime(pass.ended.at)}`
        : `stopped (${pass.ended.outcome}) at ${formatTime(pass.ended.at)}`;
  const totals = pass.lanes.reduce(
    (sum, lane) => ({
      pages: sum.pages + lane.pages,
      items: sum.items + lane.items,
      writeMs: sum.writeMs + lane.writeMs,
    }),
    { pages: 0, items: 0, writeMs: 0 }
  );
  return `${lanes}; ${state}; ${pass.streams} streams, ${totals.pages} pages, ${totals.items} items, write ${formatDuration(totals.writeMs)}.`;
}

function PassSection(props: { name: string; pass: SyncDebugPass }) {
  return (
    <SettingsSection title={props.name} description={passSummary(props.pass)}>
      <SettingsCard>
        <Show
          when={props.pass.lanes.length > 0}
          fallback={
            <div class="px-4 py-3 text-sm text-ink-muted">
              No stream of this pass has ended yet.
            </div>
          }
        >
          <For each={props.pass.lanes}>{(lane) => <LaneRow lane={lane} />}</For>
        </Show>
      </SettingsCard>
    </SettingsSection>
  );
}

function streamFacts(stream: SyncDebugStream): string {
  const facts = [formatDuration(stream.durationMs)];
  if (stream.status !== undefined) facts.push(`HTTP ${stream.status}`);
  if (stream.failureClass) facts.push(stream.failureClass);
  if (stream.stop) facts.push(`stopped by ${stream.stop}`);
  if (stream.written) {
    facts.push(formatBytes(stream.written.bytes));
    facts.push(`${stream.written.pages} pages`);
    facts.push(`${stream.written.items} items`);
    facts.push(`${stream.written.lanes} lanes`);
  }
  if (stream.failedLanes > 0) facts.push(`${stream.failedLanes} lanes failed`);
  return facts.join(' · ');
}

function StreamRow(props: { stream: SyncDebugStream }) {
  const succeeded = () =>
    ['complete', 'maxPages', 'deadline'].includes(props.stream.outcome);
  return (
    <div class="flex flex-col gap-1 px-4 py-2.5">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <span class="text-sm text-ink">
          #{props.stream.index} · {props.stream.pass} pass
        </span>
        <span
          class={cn(
            'font-mono text-xs',
            succeeded() ? 'text-ink-muted' : 'text-failure'
          )}
        >
          {props.stream.outcome}
        </span>
      </div>
      <div class="break-words text-xs text-ink-muted tabular-nums">
        Ended {formatTime(props.stream.endedAt)} · {streamFacts(props.stream)}
      </div>
    </div>
  );
}

function pagedText(paged: NonNullable<SyncDebugState['paged']>): string {
  if (!paged.ended) return 'Running';
  return `${paged.ended.outcome} at ${formatTime(paged.ended.at)}`;
}

/** The summary rows of a recorded run, inside the cache sync card. */
function SyncDebugSummary(props: { state: SyncDebugState; now: number }) {
  const status = () => overallStatus(props.state);
  return (
    <>
      <SettingsRow label="Status" description={statusDescription(props.state)}>
        <Badge size="sm" variant={status().variant}>
          {status().label}
        </Badge>
      </SettingsRow>
      <SettingsRow
        label="Mode"
        description={
          props.state.pagedReason
            ? `Paging because ${pagedReasonText(props.state.pagedReason)}.`
            : undefined
        }
      >
        <span class="text-sm text-ink">
          {props.state.mode === 'streamed' ? 'Streamed' : 'Paged'}
        </span>
      </SettingsRow>
      <Show when={props.state.paged}>
        {(paged) => (
          <SettingsRow
            label="Paged backfill"
            description={`Started ${formatTime(paged().startedAt)}.`}
          >
            <span class="text-sm text-ink">{pagedText(paged())}</span>
          </SettingsRow>
        )}
      </Show>
      <Show when={props.state.session}>
        {(session) => (
          <SettingsRow
            label="Session"
            description={
              <span class="break-all font-mono text-xs">{session()}</span>
            }
          />
        )}
      </Show>
      <Show when={props.state.session}>
        <SettingsRow
          label="Now"
          description={
            props.state.activity
              ? activityText(props.state.activity, props.now)
              : 'Idle'
          }
        />
      </Show>
      <Show when={props.state.resumes > 0}>
        <SettingsRow
          label="Resumes"
          description={`${props.state.resumes} after stops; the last woken by ${props.state.resumedBy ?? 'unknown'}.`}
        />
      </Show>
    </>
  );
}

/** Each pass's lanes and the recent streams of a recorded run. */
function SyncDebugProgress(props: { state: SyncDebugState }) {
  const streams = () => [...props.state.streams].reverse();
  return (
    <>
      <Show when={props.state.passes.first}>
        {(pass) => <PassSection name={PASS_NAMES.first} pass={pass()} />}
      </Show>
      <Show when={props.state.passes.second}>
        {(pass) => <PassSection name={PASS_NAMES.second} pass={pass()} />}
      </Show>
      <Show when={streams().length > 0}>
        <SettingsSection
          title="Recent streams"
          description={`The last ${streams().length} ended streams, newest first.`}
        >
          <SettingsCard>
            <For each={streams()}>
              {(stream) => <StreamRow stream={stream} />}
            </For>
          </SettingsCard>
        </SettingsSection>
      </Show>
    </>
  );
}

/**
 * The leader tab's cache sync (`@queries/soup/sync/sync-debug`): mode,
 * progress per pass and lane, what it is doing now, and its recent streams.
 * The clock ticks only while the view is open.
 */
export function CacheSyncDebug() {
  const streamedFlag = useFeatureFlag(enableStreamedCacheSync);
  const [now, setNow] = createSignal(Date.now());
  const timer = setInterval(() => setNow(Date.now()), 1_000);
  onCleanup(() => clearInterval(timer));

  const flagText = () => {
    const flag = streamedFlag();
    if (flag.loading) return 'Loading';
    return flag.enabled ? 'On' : 'Off';
  };

  return (
    <>
      <SettingsSection
        title="Cache sync"
        description="Progress of the background sync that fills the local cache. Only the leader tab runs it."
      >
        <SettingsCard>
          <SettingsRow
            label="Streamed sync flag"
            description="enable-streamed-cache-sync, for this client."
          >
            <span class="text-sm text-ink">{flagText()}</span>
          </SettingsRow>
          <Show
            when={syncDebug()}
            fallback={
              <SettingsRow
                label="Not running in this tab"
                description="This tab has not run the sync since it loaded; another tab may lead it."
              />
            }
          >
            {(state) => <SyncDebugSummary state={state()} now={now()} />}
          </Show>
        </SettingsCard>
      </SettingsSection>
      <Show when={syncDebug()}>
        {(state) => <SyncDebugProgress state={state()} />}
      </Show>
    </>
  );
}
