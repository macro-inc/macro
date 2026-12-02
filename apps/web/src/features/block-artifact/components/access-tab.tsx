import { formatLocale, t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import { fireAndForget } from '@core/util/fireAndForget';
import type { RefreshesResponse } from '@service-storage/generated/schemas/refreshesResponse';
import type { RefreshResponse } from '@service-storage/generated/schemas/refreshResponse';
import type { SharedReadResponse } from '@service-storage/generated/schemas/sharedReadResponse';
import type { SharedReadsResponse } from '@service-storage/generated/schemas/sharedReadsResponse';
import { Button } from '@ui';
import { createSignal, For, Match, Show, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import { useArtifact } from '../queries/artifact';
import { useViewerConsent } from '../queries/consent';
import { useRefreshActions, useRefreshes } from '../queries/refresh';
import {
  sharesData,
  useSharedReadActions,
  useSharedReads,
} from '../queries/shared-reads';
import { openApproveRefresh } from './approve-refresh-dialog';
import { openApproveSharedRead } from './approve-shared-read-dialog';

function refreshedLabel(read: SharedReadResponse): string | undefined {
  if (read.frozen) return t('artifactAccess.frozen');
  if (!read.refreshedAt) return undefined;
  const time = new Intl.DateTimeFormat(formatLocale(), {
    dateStyle: 'medium',
    timeStyle: 'short',
  }).format(new Date(read.refreshedAt));
  return t('artifactAccess.refreshedAt', { time });
}

/** One read as plain words: what it shows, or that it waits. */
function readSummary(read: SharedReadResponse): string {
  if (read.databaseName != null && read.rowCount != null) {
    return t('artifactAccess.readSummary', {
      database: read.databaseName,
      count: read.rowCount,
    });
  }
  return t('artifactAccess.readPending', { name: read.name });
}

/**
 * One shared read: what it shows, when it was updated and how many people
 * see it, with the owner's Approve, Refresh and Revoke and, for everyone
 * else, who it waits for.
 */
function SharedReadRow(props: {
  documentId: string;
  read: SharedReadResponse;
  overview: SharedReadsResponse;
  busy: boolean;
  onFailed: () => void;
}) {
  const actions = useSharedReadActions(() => props.documentId);
  const ownerName = () => props.overview.owner?.name ?? '';
  const pending = () =>
    props.read.status === 'waiting' || props.read.status === 'changed';

  const run = (action: Promise<unknown>) =>
    fireAndForget(
      action.catch(() => props.onFailed()),
      'artifact-shared-read'
    );

  return (
    <div class="flex flex-wrap items-center gap-2 text-sm">
      <div class="min-w-0 flex-1">
        <div class="font-medium">{props.read.name}</div>
        <div class="text-ink-muted">
          {readSummary(props.read)}
          <Show when={refreshedLabel(props.read)}>
            {(label) => <span> · {label()}</span>}
          </Show>
          <Show when={props.read.grantedQueryId}>
            <span>
              {' · '}
              {t('artifactAccess.seenBy', {
                count: props.overview.audience,
              })}
            </span>
          </Show>
        </div>
        <Switch>
          <Match when={props.read.status === 'changed'}>
            <div class="text-xs text-ink-muted">
              <Show
                when={props.overview.callerIsOwner}
                fallback={t('artifactAccess.changedWaiting', {
                  name: ownerName(),
                })}
              >
                {t('artifactAccess.changedReview')}
              </Show>
            </div>
          </Match>
          <Match when={props.read.status === 'undeclared'}>
            <div class="text-xs text-ink-muted">
              {t('artifactAccess.undeclared')}
            </div>
          </Match>
        </Switch>
      </div>
      <Show
        when={props.overview.callerIsOwner}
        fallback={
          <Show when={props.read.status === 'waiting'}>
            <span class="text-xs text-ink-muted">
              {t('artifactAccess.waitingFor', { name: ownerName() })}
            </span>
          </Show>
        }
      >
        <Show when={pending()}>
          <Button
            size="sm"
            disabled={props.busy}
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
            variant="secondary"
            size="sm"
            disabled={props.busy || actions.refresh.isPending}
            onClick={() => run(actions.refresh.mutateAsync(props.read.name))}
          >
            {t('artifactAccess.refresh')}
          </Button>
        </Show>
        <Show when={props.read.grantedQueryId}>
          <Button
            variant="ghost"
            size="sm"
            disabled={props.busy || actions.revoke.isPending}
            onClick={() => run(actions.revoke.mutateAsync(props.read.name))}
          >
            {t('artifactAccess.revoke')}
          </Button>
        </Show>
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
 * last ran, with the owner's Approve and Revoke and, for everyone else, who
 * it waits for.
 */
function RefreshRow(props: {
  documentId: string;
  refresh: RefreshResponse;
  overview: RefreshesResponse;
  onFailed: () => void;
}) {
  const actions = useRefreshActions(() => props.documentId);
  const terms = () => props.refresh.approved ?? props.refresh.declared;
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

  return (
    <div class="flex flex-wrap items-center gap-2 text-sm">
      <div class="min-w-0 flex-1">
        <div class="font-medium">{props.refresh.name}</div>
        <div class="text-ink-muted">
          <Show
            when={props.refresh.routineName}
            fallback={t('artifactAccess.refreshPending', {
              name: props.refresh.name,
            })}
          >
            {(routine) =>
              t('artifactAccess.refreshRoutine', { routine: routine() })
            }
          </Show>
          <Show when={terms()}>
            {(current) => (
              <span>
                {' · '}
                {t('artifactAccess.refreshGap', {
                  count: Math.max(1, Math.round(current().gapSeconds / 60)),
                })}
              </span>
            )}
          </Show>
          <Show when={lastRunLabel(props.refresh)}>
            {(label) => <span> · {label()}</span>}
          </Show>
        </div>
        <Show when={refreshNote(props.refresh, props.overview)}>
          {(note) => <div class="text-xs text-ink-muted">{note()}</div>}
        </Show>
      </div>
      <Show
        when={props.overview.callerIsOwner}
        fallback={
          <Show when={props.refresh.status === 'waiting'}>
            <span class="text-xs text-ink-muted">
              {t('artifactAccess.waitingFor', {
                name: props.overview.owner?.name ?? '',
              })}
            </span>
          </Show>
        }
      >
        <Show when={pending()}>
          <Button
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
    </div>
  );
}

/**
 * The share dialog's Access tab for an artifact: that the page uses each
 * viewer's own access, its own data, and the reads its owner shares through
 * it. It never lists the calls a page makes; Macro does not know them.
 */
export function ArtifactAccessTab(props: { documentId: string }) {
  const overview = useSharedReads(() => props.documentId);
  const refreshes = useRefreshes(() => props.documentId);
  const refreshData = () => (refreshes.isSuccess ? refreshes.data : undefined);
  const artifact = useArtifact(() => props.documentId);
  const consent = useViewerConsent(() => props.documentId);
  const [failed, setFailed] = createSignal(false);

  const data = () => (overview.isSuccess ? overview.data : undefined);
  // Drive leaves an artifact's database out of its lists, so this is where
  // its owner and viewers open it.
  const ownDatabaseId = () =>
    artifact.isSuccess ? artifact.data.databaseId : null;
  const openOwnDatabase = (databaseId: string) =>
    globalSplitManager()?.openWithSplit(
      { type: 'database', id: databaseId },
      { preferNewSplit: true, activate: true, referredFrom: null }
    );

  return (
    <div class="flex flex-col gap-4 p-4 text-sm text-ink">
      <Show when={data() && !data()?.callerIsOwner && sharesData(data())}>
        <p role="note" class="rounded-md bg-panel px-3 py-2 text-ink-muted">
          {t('artifactAccess.onlyOwnerShares', {
            name: data()?.owner?.name ?? '',
          })}
        </p>
      </Show>
      <section class="flex flex-col gap-1">
        <h3 class="text-xs text-ink-muted">
          {t('artifactAccess.usesYourAccess')}
        </h3>
        <p>{t('artifactAccess.usesYourAccessBody')}</p>
        <Show
          when={consent.granted()}
          fallback={
            <Button
              variant="secondary"
              size="sm"
              class="self-start"
              onClick={() =>
                fireAndForget(consent.allow(), 'artifact-viewer-consent')
              }
            >
              {t('artifactAccess.allowConsent')}
            </Button>
          }
        >
          <Button
            variant="secondary"
            size="sm"
            class="self-start"
            onClick={() =>
              fireAndForget(consent.withdraw(), 'artifact-viewer-consent')
            }
          >
            {t('artifactAccess.withdrawConsent')}
          </Button>
        </Show>
      </section>
      <section class="flex flex-col gap-1">
        <h3 class="text-xs text-ink-muted">{t('artifactAccess.ownData')}</h3>
        <Show
          when={ownDatabaseId()}
          fallback={
            <p class="text-ink-muted">{t('artifactAccess.ownDataNone')}</p>
          }
        >
          {(databaseId) => (
            <Button
              variant="secondary"
              size="sm"
              class="self-start"
              onClick={() => openOwnDatabase(databaseId())}
            >
              {t('artifactAccess.openOwnDatabase')}
            </Button>
          )}
        </Show>
      </section>
      <section
        aria-label={t('artifactAccess.sharedByTeam')}
        class="flex flex-col gap-2 border-t border-edge-muted pt-3"
      >
        <h3 class="text-xs text-ink-muted">
          <Show
            when={data()?.owner}
            fallback={t('artifactAccess.sharedByTeam')}
          >
            {(owner) => t('artifactAccess.sharedBy', { name: owner().name })}
          </Show>
        </h3>
        <Show when={data() && !data()?.owner}>
          <p class="text-ink-muted">{t('artifactAccess.teamOwned')}</p>
        </Show>
        <Show when={failed()}>
          <p role="alert" class="text-xs text-failure-ink">
            {t('artifactAccess.actionFailed')}
          </p>
        </Show>
        <Show
          when={(data()?.reads.length ?? 0) > 0}
          fallback={
            <Show when={data()}>
              <p class="text-ink-muted">{t('artifactAccess.noSharedReads')}</p>
            </Show>
          }
        >
          <For each={data()?.reads ?? []}>
            {(read) => (
              <Show when={data()}>
                {(current) => (
                  <SharedReadRow
                    documentId={props.documentId}
                    read={read}
                    overview={current()}
                    busy={false}
                    onFailed={() => setFailed(true)}
                  />
                )}
              </Show>
            )}
          </For>
        </Show>
      </section>
      <Show when={(refreshData()?.refreshes.length ?? 0) > 0}>
        <section
          aria-label={t('artifactAccess.refreshesHeading')}
          class="flex flex-col gap-2 border-t border-edge-muted pt-3"
        >
          <h3 class="text-xs text-ink-muted">
            {t('artifactAccess.refreshesHeading')}
          </h3>
          <For each={refreshData()?.refreshes ?? []}>
            {(refresh) => (
              <Show when={refreshData()}>
                {(current) => (
                  <RefreshRow
                    documentId={props.documentId}
                    refresh={refresh}
                    overview={current()}
                    onFailed={() => setFailed(true)}
                  />
                )}
              </Show>
            )}
          </For>
        </section>
      </Show>
    </div>
  );
}
