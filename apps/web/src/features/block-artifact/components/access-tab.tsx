import { formatLocale, t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import { fireAndForget } from '@core/util/fireAndForget';
import type { SharedReadResponse } from '@service-storage/generated/schemas/sharedReadResponse';
import type { SharedReadsResponse } from '@service-storage/generated/schemas/sharedReadsResponse';
import { Button } from '@ui';
import { createSignal, For, Match, Show, Switch } from 'solid-js';
import { useArtifact } from '../queries/artifact';
import { useViewerConsent } from '../queries/consent';
import {
  sharesData,
  useSharedReadActions,
  useSharedReads,
} from '../queries/shared-reads';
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

/**
 * The share dialog's Access tab for an artifact: that the page uses each
 * viewer's own access, its own data, and the reads its owner shares through
 * it. It never lists the calls a page makes; Macro does not know them.
 */
export function ArtifactAccessTab(props: { documentId: string }) {
  const overview = useSharedReads(() => props.documentId);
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
    </div>
  );
}
