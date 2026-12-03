import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableStreamedCacheSync } from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import type { SyncLaneState, SyncPass } from '@graphql-cache/sync-protocol';
import {
  lanesDone,
  passLaneRows,
  type SyncLaneProgress,
  type SyncLaneRow,
  type SyncPassStart,
  syncPassStart,
  unlistedSavedLanes,
} from '@queries/soup/sync/lane-status';
import type { PagedSyncReason } from '@queries/soup/sync/policy';
import {
  type SyncDebugActivity,
  type SyncDebugHistory,
  type SyncDebugSessionSummary,
  type SyncDebugState,
  type SyncDebugStream,
  syncDebug,
} from '@queries/soup/sync/sync-debug';
import { readSyncDebugHistory } from '@queries/soup/sync/sync-debug-history';
import { getGraphqlSoupCacheHost } from '@service-storage/graphql-soup';
import { Badge, type BadgeVariant, cn } from '@ui';
import {
  type Accessor,
  createMemo,
  createSignal,
  For,
  Index,
  onCleanup,
  Show,
} from 'solid-js';
import { SettingsCard, SettingsRow, SettingsSection } from '../primitives';

/** How often the open view reads saved lane state and stored history. */
const REFRESH_MS = 1_000;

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
const formatDateTime = (at: number) => new Date(at).toLocaleString();

const sessionLabel = (number: number) => `S${number}`;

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
  if (state.paged?.ended?.outcome === 'failed')
    return { label: 'Paging failed', variant: 'outline' };
  if (state.paged) return { label: 'Paging', variant: 'secondary' };
  return { label: 'Syncing', variant: 'accent' };
}

function statusDescription(state: SyncDebugState): string {
  const started = `Session ${sessionLabel(state.run)}, started ${formatTime(state.startedAt)}`;
  if (state.syncedAt !== undefined) {
    const took = formatDuration(state.syncedAt - state.startedAt);
    return `${started}; synced in ${took}, at ${formatTime(state.syncedAt)}.`;
  }
  return `${started}.`;
}

/** One line for a session this tab does not run. */
function sessionText(session: SyncDebugSessionSummary): string {
  const facts = [
    `${session.mode} sync started ${formatDateTime(session.startedAt)}`,
  ];
  if (session.pagedReason)
    facts.push(`paging because ${pagedReasonText(session.pagedReason)}`);
  for (const pass of ['first', 'second'] as const) {
    const recorded = session.passes[pass];
    if (!recorded) continue;
    const name = PASS_NAMES[pass].toLowerCase();
    facts.push(
      recorded.ended
        ? `${name} ${recorded.ended.outcome} at ${formatTime(recorded.ended.at)}`
        : `${name} not ended`
    );
  }
  if (session.syncedAt !== undefined)
    facts.push(`all data synced at ${formatTime(session.syncedAt)}`);
  else if (session.interruptedAt !== undefined)
    facts.push(`stopped at ${formatTime(session.interruptedAt)}`);
  return `${facts.join('; ')}.`;
}

/** What the view knows of the cache's saved lane state. */
type SavedLanes =
  | { kind: 'waiting' }
  /** No cache host, or one that cannot stream. */
  | { kind: 'no_host' }
  /** A native build older than the read. */
  | { kind: 'unsupported' }
  | { kind: 'read'; lanes: SyncLaneState[]; at: number }
  /** The last read failed; `lanes` is the last one that did not. */
  | { kind: 'failed'; message: string; lanes?: SyncLaneState[]; at?: number };

const savedLanesOf = (saved: SavedLanes): SyncLaneState[] | undefined =>
  saved.kind === 'read' || saved.kind === 'failed' ? saved.lanes : undefined;

function savedLanesText(saved: SavedLanes): string {
  switch (saved.kind) {
    case 'waiting':
      return 'Reading…';
    case 'no_host':
      return 'This cache host cannot stream, so it keeps no lane state.';
    case 'unsupported':
      return "This build can't report lane state: lanes show only what this tab's streams reported.";
    case 'read':
      return `Read at ${formatTime(saved.at)}, every second while this view is open.`;
    case 'failed': {
      const shown =
        saved.at === undefined
          ? ''
          : `; showing the read at ${formatTime(saved.at)}`;
      return `The last read failed (${saved.message})${shown}.`;
    }
  }
}

/**
 * Reads every lane's saved state through the cache host each time the
 * returned function is called, unless the tab is hidden or a read is still
 * out. Only the open view calls it, never the sync loop; hosts answer it as
 * a read between the run's writes.
 */
function createSavedLanes(): [Accessor<SavedLanes>, () => void] {
  const [saved, setSaved] = createSignal<SavedLanes>({ kind: 'waiting' });
  let reading = false;
  let open = true;
  onCleanup(() => {
    open = false;
  });

  const read = async () => {
    if (reading || document.visibilityState === 'hidden') return;
    reading = true;
    try {
      const sync = getGraphqlSoupCacheHost()?.sync;
      if (!sync) {
        setSaved({ kind: 'no_host' });
        return;
      }
      const lanes = await sync.lanes();
      if (!open) return;
      setSaved(
        lanes === undefined
          ? { kind: 'unsupported' }
          : { kind: 'read', lanes, at: Date.now() }
      );
    } catch (error) {
      if (!open) return;
      const message = error instanceof Error ? error.message : String(error);
      setSaved((before) => {
        const failed: SavedLanes = { kind: 'failed', message };
        if (before.kind === 'read' || before.kind === 'failed') {
          if (before.lanes) failed.lanes = before.lanes;
          if (before.at !== undefined) failed.at = before.at;
        }
        return failed;
      });
    } finally {
      reading = false;
    }
  };
  return [saved, () => fireAndForget(read(), 'cache-sync-debug')];
}

const STATUS_BADGES: Record<
  SyncLaneProgress,
  { label: string; variant: BadgeVariant; class?: string }
> = {
  done: { label: 'Done this pass', variant: 'success' },
  in_progress: { label: 'In progress', variant: 'accent' },
  not_started: { label: 'Not started', variant: 'secondary' },
  done_earlier: { label: 'Done earlier', variant: 'outline' },
  failed: { label: 'Failed', variant: 'outline', class: 'text-failure' },
  skipped: { label: 'Skipped', variant: 'outline', class: 'text-alert-ink' },
  off: { label: 'Off', variant: 'outline' },
};

function laneFacts(row: SyncLaneRow): string {
  const facts: string[] = [];
  if (row.windows) {
    facts.push(`${row.windows.done} windows done this pass`);
    if (row.windows.inProgress > 0)
      facts.push(`${row.windows.inProgress} in progress`);
  }
  const thisPass = row.status === 'in_progress' || row.status === 'done';
  if (thisPass || row.windows) {
    facts.push(`${row.pages} pages`, `${row.items} items`);
  } else if (row.pages > 0) {
    facts.push(`last pass ${row.pages} pages, ${row.items} items`);
  }
  if (row.status !== 'done' && row.completedAt !== undefined)
    facts.push(`last done ${formatDateTime(row.completedAt)}`);
  if (row.writeMs !== undefined)
    facts.push(`write ${formatDuration(row.writeMs)}`);
  if (row.failures > 0) facts.push(`${row.failures} failures`);
  return facts.join(' · ');
}

function LaneRow(props: { row: SyncLaneRow }) {
  const badge = () => STATUS_BADGES[props.row.status];
  return (
    <div class="flex flex-col gap-1 px-4 py-2.5">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <span class="min-w-0 break-all font-mono text-sm text-ink">
          {props.row.id}
        </span>
        <Badge size="xs" variant={badge().variant} class={badge().class}>
          {badge().label}
        </Badge>
      </div>
      <Show when={laneFacts(props.row)}>
        {(facts) => (
          <div class="text-xs text-ink-muted tabular-nums">{facts()}</div>
        )}
      </Show>
      <Show when={props.row.status !== 'done' && props.row.error}>
        {(error) => (
          <div class="break-words text-xs text-failure">{error()}</div>
        )}
      </Show>
    </div>
  );
}

/** How far the pass is, and which session's pass "this pass" is. */
function passDescription(
  rows: readonly SyncLaneRow[],
  start: SyncPassStart | undefined
): string {
  const { done, total } = lanesDone(rows);
  const lanes = `${done} of ${total} lanes done`;
  if (!start) {
    return `${lanes}. No recorded session began this pass, so lanes show only when they last completed.`;
  }
  const began = `${sessionLabel(start.session)}'s pass, started ${formatTime(start.at)}`;
  const { recorded } = start;
  if (!recorded) {
    const ended = start.complete ? 'complete' : 'not complete then';
    return `${lanes} since ${began} (${ended}); this tab does not run it.`;
  }
  let state = 'running';
  if (recorded.ended?.outcome === 'complete')
    state = `complete at ${formatTime(recorded.ended.at)}`;
  else if (recorded.ended)
    state = `stopped (${recorded.ended.outcome}) at ${formatTime(recorded.ended.at)}`;
  const writeMs = recorded.lanes.reduce((sum, lane) => sum + lane.writeMs, 0);
  return `${lanes} since ${began}; ${state}; ${recorded.streams} streams, write ${formatDuration(writeMs)}.`;
}

function PassSection(props: {
  pass: SyncPass;
  rows: SyncLaneRow[];
  start: SyncPassStart | undefined;
}) {
  return (
    <SettingsSection
      title={PASS_NAMES[props.pass]}
      description={passDescription(props.rows, props.start)}
    >
      <SettingsCard>
        <Index each={props.rows}>{(row) => <LaneRow row={row()} />}</Index>
      </SettingsCard>
    </SettingsSection>
  );
}

function unlistedFacts(lane: SyncLaneState): string {
  const facts = [`${lane.pages} pages`, `${lane.items} items`];
  if (lane.resume !== null) facts.push('has a resume point');
  if (lane.completedAt) facts.push(`last done ${lane.completedAt}`);
  return facts.join(' · ');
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

function StreamRow(props: {
  stream: SyncDebugStream;
  current: number | undefined;
}) {
  const succeeded = () =>
    ['complete', 'maxPages', 'deadline'].includes(props.stream.outcome);
  const earlier = () => props.stream.session !== props.current;
  return (
    <div class="flex flex-col gap-1 px-4 py-2.5">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <span class={cn('text-sm', earlier() ? 'text-ink-muted' : 'text-ink')}>
          {sessionLabel(props.stream.session)} #{props.stream.index} ·{' '}
          {props.stream.pass} pass
          <Show when={earlier()}> · earlier session</Show>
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
        Ended {formatDateTime(props.stream.endedAt)} ·{' '}
        {streamFacts(props.stream)}
      </div>
    </div>
  );
}

function pagedText(paged: NonNullable<SyncDebugState['paged']>): string {
  if (!paged.ended) return 'Running';
  return `${paged.ended.outcome} at ${formatTime(paged.ended.at)}`;
}

/** The summary rows of the session this tab runs, inside the cache sync
 * card. */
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

/**
 * The cache sync (`@queries/soup/sync/sync-debug`): mode, each pass's lanes
 * in load order with their saved state (`lane-status.ts`), what the sync is
 * doing now, earlier sessions and recent streams. The leader tab shows the
 * session it runs; another tab, or a page whose sync has not started, shows
 * what browser storage holds. The clock and both reads run only while the
 * view is open.
 */
export function CacheSyncDebug() {
  const streamedFlag = useFeatureFlag(enableStreamedCacheSync);
  const userId = useUserId();
  const [now, setNow] = createSignal(Date.now());
  const [stored, setStored] = createSignal<SyncDebugHistory>();
  const [saved, readSavedLanes] = createSavedLanes();
  // The session this tab runs. Once this tab stops it (another tab took the
  // lead), the view shows what the leading tab stores instead.
  const running = createMemo(() => {
    const state = syncDebug();
    return state?.interruptedAt === undefined ? state : undefined;
  });

  // A tab that runs no sync reads what the tab that does stores.
  const refresh = () => {
    setNow(Date.now());
    const user = userId();
    const recording = running() !== undefined;
    setStored(
      recording || user === undefined ? undefined : readSyncDebugHistory(user)
    );
    readSavedLanes();
  };
  refresh();
  const timer = setInterval(refresh, REFRESH_MS);
  onCleanup(() => clearInterval(timer));

  const flagText = () => {
    const flag = streamedFlag();
    if (flag.loading) return 'Loading';
    return flag.enabled ? 'On' : 'Off';
  };

  /** Sessions before this tab's, or every stored one in another tab. */
  const sessions = () => running()?.earlier ?? stored()?.sessions ?? [];
  const streams = () =>
    [...(running()?.streams ?? stored()?.streams ?? [])].reverse();
  const currentSession = () =>
    running()?.run ?? stored()?.sessions.at(-1)?.number;
  const calendar = () =>
    running()?.calendar ?? stored()?.sessions.at(-1)?.calendar;

  const passes = createMemo(() =>
    (['first', 'second'] as const).map((pass) => {
      const start = syncPassStart(pass, running(), sessions());
      const rows = passLaneRows({
        pass,
        saved: savedLanesOf(saved()),
        start,
        calendar: calendar(),
      });
      return { pass, start, rows };
    })
  );
  const unlisted = () => unlistedSavedLanes(savedLanesOf(saved()) ?? []);
  // In another tab the last stored session is the one the leader runs.
  const lastStored = () => (running() ? undefined : sessions().at(-1));
  const earlierSessions = () =>
    lastStored() ? sessions().slice(0, -1) : sessions();

  return (
    <>
      <SettingsSection
        title="Cache sync"
        description="Progress of the background sync that fills the local cache. Only the leader tab runs it; every tab reads the lane state the cache saved."
      >
        <SettingsCard>
          <SettingsRow
            label="Streamed sync flag"
            description="enable-streamed-cache-sync, for this client."
          >
            <span class="text-sm text-ink">{flagText()}</span>
          </SettingsRow>
          <Show
            when={running()}
            fallback={
              <SettingsRow
                label="Not running in this tab"
                description="This tab does not run the sync now; another tab may lead it."
              />
            }
          >
            {(state) => <SyncDebugSummary state={state()} now={now()} />}
          </Show>
          <Show when={lastStored()}>
            {(session) => (
              <SettingsRow
                label={`Last recorded session, ${sessionLabel(session().number)}`}
                description={sessionText(session())}
              />
            )}
          </Show>
          <SettingsRow
            label="Saved lane state"
            description={savedLanesText(saved())}
          />
        </SettingsCard>
      </SettingsSection>
      <For each={passes()}>
        {(entry) => (
          <PassSection
            pass={entry.pass}
            rows={entry.rows}
            start={entry.start}
          />
        )}
      </For>
      <Show when={unlisted().length > 0}>
        <SettingsSection
          title="Other saved lanes"
          description="Saved lanes the load order does not list: lanes the server no longer runs, or newer than this build."
        >
          <SettingsCard>
            <For each={unlisted()}>
              {(lane) => (
                <SettingsRow
                  label={<span class="font-mono">{lane.id}</span>}
                  description={unlistedFacts(lane)}
                />
              )}
            </For>
          </SettingsCard>
        </SettingsSection>
      </Show>
      <Show when={earlierSessions().length > 0}>
        <SettingsSection
          title="Earlier sessions"
          description="Earlier runs of the sync for the signed-in user, newest first, kept in this browser."
        >
          <SettingsCard>
            <For each={[...earlierSessions()].reverse()}>
              {(session) => (
                <SettingsRow
                  label={sessionLabel(session.number)}
                  description={sessionText(session)}
                />
              )}
            </For>
          </SettingsCard>
        </SettingsSection>
      </Show>
      <Show when={streams().length > 0}>
        <SettingsSection
          title="Recent streams"
          description={`The last ${streams().length} ended streams, newest first, each named by the session that ran it.`}
        >
          <SettingsCard>
            <For each={streams()}>
              {(stream) => (
                <StreamRow stream={stream} current={currentSession()} />
              )}
            </For>
          </SettingsCard>
        </SettingsSection>
      </Show>
    </>
  );
}
