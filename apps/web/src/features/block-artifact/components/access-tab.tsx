import { formatLocale, t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { useCurrentTeamQuery } from '@queries/team/teams';
import type { RefreshesResponse } from '@service-storage/generated/schemas/refreshesResponse';
import type { RefreshResponse } from '@service-storage/generated/schemas/refreshResponse';
import type { SharedReadResponse } from '@service-storage/generated/schemas/sharedReadResponse';
import type { SharedReadsResponse } from '@service-storage/generated/schemas/sharedReadsResponse';
import { Button, ToggleSwitch } from '@ui';
import { createSignal, For, Match, Show, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import { useArtifact } from '../queries/artifact';
import { useViewerConsent } from '../queries/consent';
import { useGalleryListing, useSetGalleryListing } from '../queries/gallery';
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

/**
 * One shared read: what it shows, when it was updated and how many people
 * see it, with the owner's Approve, Refresh and Revoke.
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
        <Show when={readLine(props.read, props.overview)}>
          {(line) => <div class="text-ink-muted">{line()}</div>}
        </Show>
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
      <Show when={props.overview.callerIsOwner}>
        <Show
          when={
            props.onOpenRoutine &&
            (props.refresh.approved ?? props.refresh.declared)?.routineId
          }
        >
          {(routineId) => (
            <Button
              variant="ghost"
              size="sm"
              onClick={() => props.onOpenRoutine?.(routineId())}
            >
              {t('artifactAccess.openRoutine')}
            </Button>
          )}
        </Show>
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
 * last ran, with the owner's Approve and Revoke.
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

  return (
    <div class="flex flex-wrap items-center gap-2 text-sm">
      <div class="min-w-0 flex-1">
        <div class="font-medium">{props.refresh.name}</div>
        <Show when={refreshLine(props.refresh, props.overview)}>
          {(line) => <div class="text-ink-muted">{line()}</div>}
        </Show>
        <Show when={refreshNote(props.refresh, props.overview)}>
          {(note) => <div class="text-xs text-ink-muted">{note()}</div>}
        </Show>
      </div>
      <Show when={props.overview.callerIsOwner}>
        <Show
          when={
            props.onOpenRoutine &&
            (props.refresh.approved ?? props.refresh.declared)?.routineId
          }
        >
          {(routineId) => (
            <Button
              variant="ghost"
              size="sm"
              onClick={() => props.onOpenRoutine?.(routineId())}
            >
              {t('artifactAccess.openRoutine')}
            </Button>
          )}
        </Show>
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
 * The owner's switch for listing the artifact in their team's gallery, which
 * shares it with the team at Can view. It says what the team will see when
 * the artifact shares data. Only the owner sees it; an owner on no team is
 * told why there is nothing to list it in.
 */
function GallerySection(props: {
  documentId: string;
  overview: SharedReadsResponse | undefined;
  hasDatabase: boolean;
}) {
  const team = useCurrentTeamQuery(() => true);
  const isOwner = () => props.overview?.callerIsOwner === true;

  return (
    <Show when={isOwner() && team.isSuccess}>
      <Show when={team.data} fallback={<GalleryNoTeam />}>
        <GallerySwitch
          documentId={props.documentId}
          sharesData={props.hasDatabase || sharesData(props.overview)}
        />
      </Show>
    </Show>
  );
}

/** A gallery is a team's; an owner on none shares the artifact directly. */
function GalleryNoTeam() {
  return (
    <section
      aria-label={t('artifactAccess.galleryHeading')}
      class="flex flex-col gap-1 border-t border-edge-muted pt-3"
    >
      <h3 class="text-xs text-ink-muted">
        {t('artifactAccess.galleryHeading')}
      </h3>
      <p class="text-ink-muted">{t('artifactAccess.galleryNoTeam')}</p>
    </section>
  );
}

function GallerySwitch(props: { documentId: string; sharesData: boolean }) {
  const listing = useGalleryListing(
    () => props.documentId,
    () => true
  );
  const setListing = useSetGalleryListing();
  const listed = () =>
    setListing.isPending
      ? (setListing.variables?.listed ?? false)
      : listing.isSuccess && listing.data;

  return (
    <section
      aria-label={t('artifactAccess.galleryHeading')}
      class="flex flex-col gap-2 border-t border-edge-muted pt-3"
    >
      <h3 class="text-xs text-ink-muted">
        {t('artifactAccess.galleryHeading')}
      </h3>
      <ToggleSwitch
        label={t('artifactAccess.galleryListed')}
        size="md"
        checked={listed()}
        disabled={!listing.isSuccess || setListing.isPending}
        onChange={(checked) =>
          setListing.mutate({ documentId: props.documentId, listed: checked })
        }
      />
      <p class="text-ink-muted">
        {props.sharesData
          ? t('artifactAccess.galleryBodyData')
          : t('artifactAccess.galleryBody')}
      </p>
    </section>
  );
}

/**
 * The share dialog's Access tab for an artifact: that the page uses each
 * viewer's own access, its own data, and the reads its owner shares through
 * it. It never lists the calls a page makes; Macro does not know them.
 */
export function ArtifactAccessTab(props: {
  documentId: string;
  /** Open the artifact's own database, which stands behind its page. */
  onOpenDatabase?: (databaseId: string) => void;
  /** Open a routine the page runs; offered to the owner, whose it is. */
  onOpenRoutine?: (routineId: string) => void;
}) {
  const overview = useSharedReads(() => props.documentId);
  const refreshes = useRefreshes(() => props.documentId);
  const refreshData = () => (refreshes.isSuccess ? refreshes.data : undefined);
  const artifact = useArtifact(() => props.documentId);
  const consent = useViewerConsent(() => props.documentId);
  const [failed, setFailed] = createSignal(false);

  const data = () => (overview.isSuccess ? overview.data : undefined);
  const ownDatabase = () =>
    artifact.isSuccess ? artifact.data.current.declares.database : undefined;
  const databaseId = () =>
    artifact.isSuccess ? (artifact.data.databaseId ?? undefined) : undefined;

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
          when={databaseId()}
          fallback={
            <p class="text-ink-muted">
              {ownDatabase() ? null : t('artifactAccess.ownDataNone')}
            </p>
          }
        >
          {(id) => (
            <>
              <p class="text-ink-muted">{t('artifactAccess.ownDataBody')}</p>
              <Show when={props.onOpenDatabase}>
                {(open) => (
                  <Button
                    variant="secondary"
                    size="sm"
                    class="self-start"
                    onClick={() => open()(id())}
                  >
                    {t('artifactAccess.openDatabase')}
                  </Button>
                )}
              </Show>
            </>
          )}
        </Show>
      </section>
      <GallerySection
        documentId={props.documentId}
        overview={data()}
        hasDatabase={!!ownDatabaseId()}
      />
      <section
        aria-label={t('artifactAccess.sharedDataHeading')}
        class="flex flex-col gap-2 border-t border-edge-muted pt-3"
      >
        <h3 class="text-xs text-ink-muted">
          {t('artifactAccess.sharedDataHeading')}
        </h3>
        <Show when={data()}>
          {(current) => (
            <Show
              when={current().owner}
              fallback={
                <p class="text-ink-muted">{t('artifactAccess.teamOwned')}</p>
              }
            >
              {(owner) => (
                <p class="text-ink-muted">
                  {current().callerIsOwner
                    ? t('artifactAccess.sharedDataOwnerBody')
                    : t('artifactAccess.sharedDataBody', {
                        name: owner().name,
                      })}
                </p>
              )}
            </Show>
          )}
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
          <Show when={refreshData()}>
            {(current) => (
              <p class="text-ink-muted">
                {current().callerIsOwner
                  ? t('artifactAccess.refreshesOwnerBody')
                  : t('artifactAccess.refreshesBody', {
                      name: current().owner?.name ?? '',
                    })}
              </p>
            )}
          </Show>
          <For each={refreshData()?.refreshes ?? []}>
            {(refresh) => (
              <Show when={refreshData()}>
                {(current) => (
                  <RefreshRow
                    documentId={props.documentId}
                    refresh={refresh}
                    overview={current()}
                    onFailed={() => setFailed(true)}
                    onOpenRoutine={props.onOpenRoutine}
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
