import { formatLocale, t } from '@app/lib/i18n';
import { SidePanel, useSidePanel } from '@components/app/side-panel';
import { fireAndForget } from '@core/util/fireAndForget';
import type { RefreshesResponse } from '@service-storage/generated/schemas/refreshesResponse';
import type { RefreshResponse } from '@service-storage/generated/schemas/refreshResponse';
import type { SharedReadResponse } from '@service-storage/generated/schemas/sharedReadResponse';
import type { SharedReadsResponse } from '@service-storage/generated/schemas/sharedReadsResponse';
import { Button } from '@ui';
import {
  children,
  createSignal,
  For,
  type JSX,
  Match,
  onCleanup,
  type ParentProps,
  Show,
  Switch,
} from 'solid-js';
import { match } from 'ts-pattern';
import { useArtifact } from '../queries/artifact';
import { useViewerConsent } from '../queries/consent';
import {
  useRefreshActions,
  useRefreshes,
  waitingRefreshCount,
} from '../queries/refresh';
import {
  sharesData,
  useSharedReadActions,
  useSharedReads,
  waitingCount,
} from '../queries/shared-reads';
import { openApproveRefresh } from './approve-refresh-dialog';
import { openApproveSharedRead } from './approve-shared-read-dialog';

/** The side panel sections that hold what waits for the owner's approval. */
export const APPROVAL_SECTION_IDS = ['artifact-data', 'artifact-routines'];

/**
 * One item in a section: its name, one line about it, an optional note, and
 * the actions under them, which stay visible on touch.
 */
function AccessRow(
  props: ParentProps<{
    name: string;
    line?: string;
    note?: JSX.Element;
  }>
) {
  const actions = children(() => props.children);
  return (
    <div class="flex flex-col gap-1 py-1.5">
      <div class="min-w-0">
        <div class="truncate font-medium text-ink">{props.name}</div>
        <Show when={props.line}>
          {(line) => <div class="text-xs text-ink-muted">{line()}</div>}
        </Show>
        <Show when={props.note}>
          <div class="text-xs text-ink-muted">{props.note}</div>
        </Show>
      </div>
      <Show when={actions.toArray().length > 0}>
        <div class="flex flex-wrap items-center gap-1">{actions()}</div>
      </Show>
    </div>
  );
}

function FailedNote(props: { failed: boolean }) {
  return (
    <Show when={props.failed}>
      <p role="alert" class="text-xs text-failure-ink">
        {t('artifactAccess.actionFailed')}
      </p>
    </Show>
  );
}

/**
 * The viewer's own consent: whether the page acts as them, with the switch
 * to stop it or allow it again. Every viewer has one.
 */
export function ArtifactConsentRow(props: { documentId: string }) {
  const consent = useViewerConsent(() => props.documentId);

  return (
    <Show when={consent.known()}>
      <Show
        when={consent.granted()}
        fallback={
          <AccessRow
            name={t('artifactAccess.consentOff')}
            line={t('artifactAccess.consentOffLine')}
          >
            <Button
              variant="secondary"
              size="sm"
              onClick={() =>
                fireAndForget(consent.allow(), 'artifact-viewer-consent')
              }
            >
              {t('artifactAccess.allowConsent')}
            </Button>
          </AccessRow>
        }
      >
        <AccessRow
          name={t('artifactAccess.consentOn')}
          line={t('artifactAccess.consentOnLine')}
        >
          <Button
            variant="secondary"
            size="sm"
            onClick={() =>
              fireAndForget(consent.withdraw(), 'artifact-viewer-consent')
            }
          >
            {t('artifactAccess.withdrawConsent')}
          </Button>
        </AccessRow>
      </Show>
    </Show>
  );
}

function refreshedLabel(read: SharedReadResponse): string | undefined {
  if (read.frozen) return t('artifactAccess.frozen');
  if (!read.refreshedAt) return undefined;
  const time = new Intl.DateTimeFormat(formatLocale(), {
    dateStyle: 'medium',
    timeStyle: 'short',
  }).format(new Date(read.refreshedAt));
  return t('artifactAccess.refreshedAt', { time });
}

/**
 * One read as plain words: that it isn't shared yet and what the page asks
 * for, or what it shows, when it was updated and how many people see it.
 */
function readLine(read: SharedReadResponse, overview: SharedReadsResponse) {
  if (read.status === 'waiting') {
    return overview.callerIsOwner
      ? t('artifactAccess.readPendingOwner')
      : t('artifactAccess.readPending', { name: overview.owner?.name ?? '' });
  }
  const parts: string[] = [];
  if (read.databaseName != null && read.rowCount != null) {
    parts.push(
      t('artifactAccess.readSummary', {
        database: read.databaseName,
        count: read.rowCount,
      })
    );
  }
  const refreshed = refreshedLabel(read);
  if (refreshed) parts.push(refreshed);
  if (read.grantedQueryId) {
    parts.push(t('artifactAccess.seenBy', { count: overview.audience }));
  }
  return parts.join(' · ');
}

/** What changed about a read since it was approved, in words. */
function readNote(read: SharedReadResponse, overview: SharedReadsResponse) {
  return (
    <Switch>
      <Match when={read.status === 'changed'}>
        <Show
          when={overview.callerIsOwner}
          fallback={t('artifactAccess.changedWaiting', {
            name: overview.owner?.name ?? '',
          })}
        >
          {t('artifactAccess.changedReview')}
        </Show>
      </Match>
      <Match when={read.status === 'undeclared'}>
        {t('artifactAccess.undeclared')}
      </Match>
    </Switch>
  );
}

/**
 * One shared read: what it shows, when it was updated and how many people
 * see it, with the owner's Approve, Refresh now and Revoke.
 */
function SharedReadRow(props: {
  documentId: string;
  read: SharedReadResponse;
  overview: SharedReadsResponse;
  onFailed: () => void;
}) {
  const actions = useSharedReadActions(() => props.documentId);
  const pending = () =>
    props.read.status === 'waiting' || props.read.status === 'changed';
  const hasNote = () =>
    props.read.status === 'changed' || props.read.status === 'undeclared';
  const hasActions = () =>
    props.overview.callerIsOwner && (pending() || !!props.read.grantedQueryId);

  const settle = async (action: Promise<unknown>) => {
    try {
      await action;
    } catch {
      props.onFailed();
    }
  };
  const run = (action: Promise<unknown>) =>
    fireAndForget(settle(action), 'artifact-shared-read');

  return (
    <AccessRow
      name={props.read.name}
      line={readLine(props.read, props.overview) || undefined}
      note={hasNote() ? readNote(props.read, props.overview) : undefined}
    >
      <Show when={hasActions()}>
        <Show when={pending()}>
          <Button
            variant="secondary"
            size="sm"
            onClick={() =>
              openApproveSharedRead({
                documentId: props.documentId,
                name: props.read.name,
              })
            }
          >
            {props.read.status === 'changed'
              ? t('artifactAccess.review')
              : t('artifactAccess.approve')}
          </Button>
        </Show>
        <Show when={props.read.grantedQueryId && !props.read.frozen}>
          <Button
            variant="ghost"
            size="sm"
            disabled={actions.refresh.isPending}
            onClick={() => run(actions.refresh.mutateAsync(props.read.name))}
          >
            {t('artifactAccess.refresh')}
          </Button>
        </Show>
        <Show when={props.read.grantedQueryId}>
          <Button
            variant="ghost"
            size="sm"
            disabled={actions.revoke.isPending}
            onClick={() => run(actions.revoke.mutateAsync(props.read.name))}
          >
            {t('artifactAccess.revoke')}
          </Button>
        </Show>
      </Show>
    </AccessRow>
  );
}

/**
 * The data the page shows everyone: the artifact's own database, which
 * stands behind its page, and each read its owner shares through it.
 */
export function ArtifactDataList(props: {
  documentId: string;
  onOpenDatabase?: (databaseId: string) => void;
}) {
  const overview = useSharedReads(() => props.documentId);
  const artifact = useArtifact(() => props.documentId);
  const [failed, setFailed] = createSignal(false);
  const data = () => (overview.isPending ? undefined : overview.data);
  const databaseId = () =>
    artifact.isPending ? undefined : (artifact.data?.databaseId ?? undefined);

  return (
    <div class="flex flex-col">
      <Show when={data() && !data()?.callerIsOwner && sharesData(data())}>
        <p role="note" class="pb-1 text-xs text-ink-muted">
          {t('artifactAccess.onlyOwnerShares', {
            name: data()?.owner?.name ?? '',
          })}
        </p>
      </Show>
      <Show when={data() && !data()?.owner && data()?.reads.length}>
        <p class="pb-1 text-xs text-ink-muted">
          {t('artifactAccess.teamOwned')}
        </p>
      </Show>
      <FailedNote failed={failed()} />
      <Show when={databaseId()}>
        {(id) => (
          <AccessRow
            name={t('artifactAccess.ownDatabase')}
            line={t('artifactAccess.ownDatabaseLine')}
          >
            <Show when={props.onOpenDatabase}>
              {(open) => (
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => open()(id())}
                >
                  {t('artifactAccess.openDatabase')}
                </Button>
              )}
            </Show>
          </AccessRow>
        )}
      </Show>
      <Show when={data()}>
        {(current) => (
          <For each={current().reads}>
            {(read) => (
              <SharedReadRow
                documentId={props.documentId}
                read={read}
                overview={current()}
                onFailed={() => setFailed(true)}
              />
            )}
          </For>
        )}
      </Show>
    </div>
  );
}

function lastRunLabel(refresh: RefreshResponse): string | undefined {
  if (!refresh.lastRunAt) return undefined;
  const time = new Intl.DateTimeFormat(formatLocale(), {
    dateStyle: 'medium',
    timeStyle: 'short',
  }).format(new Date(refresh.lastRunAt));
  return t('artifactAccess.refreshLastRun', { time });
}

/**
 * One refresh as plain words: that it isn't running yet and what the page
 * asks for, or which routine it runs, how often at most and when it last ran.
 */
function refreshLine(refresh: RefreshResponse, overview: RefreshesResponse) {
  const terms = refresh.approved ?? refresh.declared;
  const minutes = terms
    ? Math.max(1, Math.round(terms.gapSeconds / 60))
    : undefined;
  if (refresh.status === 'waiting' && minutes !== undefined) {
    return overview.callerIsOwner
      ? t('artifactAccess.refreshPendingOwner', { count: minutes })
      : t('artifactAccess.refreshPending', {
          count: minutes,
          name: overview.owner?.name ?? '',
        });
  }
  const parts: string[] = [];
  if (refresh.routineName) {
    parts.push(
      t('artifactAccess.refreshRoutine', { routine: refresh.routineName })
    );
  }
  if (minutes !== undefined) {
    parts.push(t('artifactAccess.refreshGap', { count: minutes }));
  }
  const lastRun = lastRunLabel(refresh);
  if (lastRun) parts.push(lastRun);
  return parts.join(' · ');
}

/** Why an approved refresh does not run, or what changed, in words. */
function refreshNote(
  refresh: RefreshResponse,
  overview: RefreshesResponse
): string | undefined {
  const owner = overview.owner?.name ?? '';
  return match(refresh.status)
    .with('changed', () =>
      overview.callerIsOwner
        ? t('artifactAccess.refreshChangedReview')
        : t('artifactAccess.refreshChangedWaiting', { name: owner })
    )
    .with('routine_changed', () => t('artifactAccess.refreshRoutineChanged'))
    .with('paused', () => t('artifactAccess.refreshPaused'))
    .with('routine_unavailable', () =>
      t('artifactAccess.refreshRoutineUnavailable')
    )
    .with('undeclared', () => t('artifactAccess.refreshUndeclared'))
    .with('approved', 'waiting', () => undefined)
    .exhaustive(() => undefined);
}

/**
 * One routine the page may run: which routine, how often at most and when it
 * last ran, with the owner's Approve, Open routine and Revoke.
 */
function RefreshRow(props: {
  documentId: string;
  refresh: RefreshResponse;
  overview: RefreshesResponse;
  onFailed: () => void;
  onOpenRoutine?: (routineId: string) => void;
}) {
  const actions = useRefreshActions(() => props.documentId);
  const revoke = async () => {
    try {
      await actions.revoke.mutateAsync(props.refresh.name);
    } catch {
      props.onFailed();
    }
  };
  const pending = () =>
    props.refresh.status === 'waiting' ||
    props.refresh.status === 'changed' ||
    props.refresh.status === 'routine_changed';
  const routineId = () =>
    props.onOpenRoutine
      ? (props.refresh.approved ?? props.refresh.declared)?.routineId
      : undefined;
  const hasActions = () =>
    props.overview.callerIsOwner &&
    (pending() || !!props.refresh.approved || !!routineId());

  return (
    <AccessRow
      name={props.refresh.name}
      line={refreshLine(props.refresh, props.overview) || undefined}
      note={refreshNote(props.refresh, props.overview)}
    >
      <Show when={hasActions()}>
        <Show when={pending()}>
          <Button
            variant="secondary"
            size="sm"
            onClick={() =>
              openApproveRefresh({
                documentId: props.documentId,
                name: props.refresh.name,
              })
            }
          >
            {props.refresh.status === 'waiting'
              ? t('artifactAccess.approve')
              : t('artifactAccess.review')}
          </Button>
        </Show>
        <Show when={routineId()}>
          {(id) => (
            <Button
              variant="ghost"
              size="sm"
              onClick={() => props.onOpenRoutine?.(id())}
            >
              {t('artifactAccess.openRoutine')}
            </Button>
          )}
        </Show>
        <Show when={props.refresh.approved}>
          <Button
            variant="ghost"
            size="sm"
            disabled={actions.revoke.isPending}
            onClick={() => fireAndForget(revoke(), 'artifact-refresh')}
          >
            {t('artifactAccess.revoke')}
          </Button>
        </Show>
      </Show>
    </AccessRow>
  );
}

/** The routines of the owner's that the page may run, at most once per gap. */
export function ArtifactRoutineList(props: {
  documentId: string;
  onOpenRoutine?: (routineId: string) => void;
}) {
  const refreshes = useRefreshes(() => props.documentId);
  const [failed, setFailed] = createSignal(false);

  return (
    <div class="flex flex-col">
      <FailedNote failed={failed()} />
      <Show when={refreshes.isPending ? undefined : refreshes.data}>
        {(current) => (
          <For each={current().refreshes}>
            {(refresh) => (
              <RefreshRow
                documentId={props.documentId}
                refresh={refresh}
                overview={current()}
                onFailed={() => setFailed(true)}
                onOpenRoutine={props.onOpenRoutine}
              />
            )}
          </For>
        )}
      </Show>
    </div>
  );
}

/**
 * An artifact's sections in its Details side panel: the viewer's own
 * consent, then, when it has any, its data and the routines it runs. What
 * waits for the owner's approval counts on the panel's toggle. It never
 * lists the calls a page makes; Macro does not know them.
 */
export function ArtifactAccessSections(props: {
  documentId: string;
  /** Open the artifact's own database, which stands behind its page. */
  onOpenDatabase?: (databaseId: string) => void;
  /** Open a routine the page runs; offered to the owner, whose it is. */
  onOpenRoutine?: (routineId: string) => void;
}) {
  const panel = useSidePanel();
  const overview = useSharedReads(() => props.documentId);
  const refreshes = useRefreshes(() => props.documentId);
  const artifact = useArtifact(() => props.documentId);

  // Gate on pending, not success, so a failed refetch keeps what was shown.
  const reads = () => (overview.isPending ? undefined : overview.data);
  const routines = () => (refreshes.isPending ? undefined : refreshes.data);
  const hasData = () =>
    (!artifact.isPending && artifact.data?.databaseId != null) ||
    (reads()?.reads.length ?? 0) > 0;
  const hasRoutines = () => (routines()?.refreshes.length ?? 0) > 0;

  panel?.reportUnseenCount(
    () => waitingCount(reads()) + waitingRefreshCount(routines())
  );
  onCleanup(() => panel?.reportUnseenCount(undefined));

  return (
    <>
      <SidePanel.Section
        id="artifact-access"
        title={t('artifactAccess.yourAccessHeading')}
        defaultOpen
        order={1}
      >
        <ArtifactConsentRow documentId={props.documentId} />
      </SidePanel.Section>
      <Show when={hasData()}>
        <SidePanel.Section
          id={APPROVAL_SECTION_IDS[0]}
          title={t('artifactAccess.dataHeading')}
          defaultOpen
          order={2}
        >
          <ArtifactDataList
            documentId={props.documentId}
            onOpenDatabase={props.onOpenDatabase}
          />
        </SidePanel.Section>
      </Show>
      <Show when={hasRoutines()}>
        <SidePanel.Section
          id={APPROVAL_SECTION_IDS[1]}
          title={t('artifactAccess.routinesHeading')}
          defaultOpen
          order={3}
        >
          <ArtifactRoutineList
            documentId={props.documentId}
            onOpenRoutine={props.onOpenRoutine}
          />
        </SidePanel.Section>
      </Show>
    </>
  );
}
