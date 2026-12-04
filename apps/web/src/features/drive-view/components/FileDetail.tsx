import {
  DocumentAccessDenied,
  useSharedAccessUpdates,
} from '@app/features/access-requests/access-requests';
import { shareEntity } from '@app/features/access-requests/core/types';
import { useAnalytics } from '@app/lib/analytics/analytics-context';
import { useFlow, usePending } from '@app/observability/flow';
import { useSplitHeaderScope } from '@components/app/SplitHeaderScope';
import {
  DocumentFileSidePanelSections,
  SidePanel,
} from '@components/app/side-panel';
import type { BlockName } from '@core/block';
import { toEntityLoadError } from '@core/component/EntityLoadGate';
import { FileDisplayFailedPanel } from '@core/component/FileDisplayFailedPanel';
import { PreviewPendingPanel } from '@core/component/PreviewPendingPanel';
import {
  getPermissions,
  hasPermissions,
  Permissions,
} from '@core/component/SharePermissions';
import { useIsAuthenticated } from '@core/context/user';
import { trackOpen } from '@core/internal/track-open';
import { fireAndForget } from '@core/util/fireAndForget';
import { lazyNamed } from '@core/util/lazyNamed';
import { isPreviewFailed, isPreviewPending } from '@core/util/preview-pending';
import { StaleCacheAuthorityError } from '@graphql-cache/authority';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import SpinnerIcon from '@icon/system/regular/spinner.svg';
import { type Span, Telemetry } from '@macro-inc/observability';
import type { AccessLevel } from '@service-storage/generated/schemas/accessLevel';
import type { DocumentMetadata } from '@service-storage/generated/schemas/documentMetadata';
import {
  createContext,
  createEffect,
  createResource,
  ErrorBoundary,
  type JSX,
  Match,
  onCleanup,
  type ParentProps,
  type ResourceFetcherInfo,
  Show,
  Suspense,
  Switch,
  untrack,
  useContext,
} from 'solid-js';

const PreviewFailedPanel = lazyNamed(
  () => import('@core/component/PreviewFailedPanel'),
  'PreviewFailedPanel'
);

const UnavailableHeaderContext = createContext<() => JSX.Element>();

/**
 * The header a host shows while a file's body says it can't show the file:
 * the file's own header comes from its load, which never finished.
 */
export const FileDetailUnavailableHeader = UnavailableHeaderContext.Provider;

/** The header an enclosing host provides, for a host inside it to add to. */
export function useFileDetailUnavailableHeader() {
  return useContext(UnavailableHeaderContext);
}

type FileDetailPublication<T> = {
  data: T;
  generation: string;
  attempt: number;
  request: number;
};

export type FileDetailLayoutProps = ParentProps<{
  documentId: string;
  documentMetadata: DocumentMetadata;
  userAccessLevel: AccessLevel;
  defaultSidePanelOpen?: boolean;
}>;

export function FileDetailLayout(props: FileDetailLayoutProps) {
  // A hosted split header carries the details toggle, as the block's does.
  const hostedHeader = useSplitHeaderScope();
  const permissions = () => getPermissions(props.userAccessLevel);
  const canEdit = () => hasPermissions(permissions(), Permissions.CAN_EDIT);

  return (
    <SidePanel.Layout
      floating
      defaultOpen={props.defaultSidePanelOpen ?? false}
      persistKey={`file:${props.documentId}`}
      headerToggle={!!hostedHeader}
    >
      <DocumentFileSidePanelSections
        documentId={props.documentId}
        documentName={props.documentMetadata.documentName}
        canEdit={canEdit()}
      />
      <div class="relative size-full min-h-0 min-w-0 overflow-hidden">
        {props.children}
      </div>
    </SidePanel.Layout>
  );
}

function FileDetailBodyState(props: {
  label: string;
  downloadDocumentId?: string;
  error?: unknown;
  onRetry?: () => void;
}) {
  return (
    <Show
      when={props.error !== undefined}
      fallback={
        <div class="grid size-full place-items-center text-ink-muted">
          <SpinnerIcon
            aria-hidden={false}
            aria-label={`Loading ${props.label}`}
            class="size-5 animate-spin"
          />
        </div>
      }
    >
      <FileDisplayFailedPanel
        label={props.label}
        downloadDocumentId={props.downloadDocumentId}
        onRetry={props.onRetry}
      />
    </Show>
  );
}

export function FileDetailLoadGate<
  T extends { userAccessLevel: AccessLevel },
>(props: {
  documentId: string;
  /** The block the document opens as, reported on `open_entity`. */
  entityType: BlockName;
  label: string;
  /** Whether a file that failed to display offers its stored upload. */
  offersDownload?: boolean;
  load: (documentId: string, parentSpan?: Span) => Promise<T>;
  /** Retires query-adapter credentials before the one identity retry. */
  recover: (documentId: string) => Promise<void>;
  /**
   * Releases what a load opened, such as a markdown document's sync source,
   * once its result can no longer be shown: its content replaced or removed,
   * superseded by a newer load, resolved after the gate unmounted, or on
   * unmount.
   */
  dispose?: (data: T) => void;
  /** Releases a result that never reached its viewer; shown viewers own it. */
  discard?: (data: T) => void;
  /** Whether a load counts as an open; off where the host already counted it. */
  recordsOpen?: boolean;
  children: (data: T) => JSX.Element;
}) {
  const analytics = useAnalytics();
  const authenticated = useIsAuthenticated();
  const downloadDocumentId = () =>
    props.offersDownload ? props.documentId : undefined;
  const flow = useFlow();
  const unavailableHeader = useContext(UnavailableHeaderContext);
  // Shown results are released when their content is disposed (after the
  // editor it rendered); the rest here. Each result is released once.
  const released = new WeakSet<T>();
  const handedToViewer = new WeakSet<T>();
  const release = (data: T | undefined) => {
    if (data === undefined || released.has(data)) return;
    released.add(data);
    props.dispose?.(data);
    if (!handedToViewer.has(data)) props.discard?.(data);
  };
  let unmounted = false;
  let latestLoad = 0;
  let current: T | undefined;
  const load = async (
    documentId: string,
    info: ResourceFetcherInfo<FileDetailPublication<T> | undefined, number>
  ): Promise<FileDetailPublication<T> | undefined> => {
    const request = ++latestLoad;
    const superseded = () => unmounted || request !== latestLoad;
    const firstAttempt =
      typeof info.refetching === 'number' ? info.refetching : 0;
    const recover = async () => {
      await cacheSessionGeneration.settled();
      if (superseded()) return false;
      if (cacheSessionGeneration.state().paused)
        throw new StaleCacheAuthorityError();
      await props.recover(documentId);
      return !superseded();
    };
    if (firstAttempt === 1 && !(await recover())) return undefined;
    for (let attempt = firstAttempt; attempt < 2; attempt++) {
      const generation = cacheSessionGeneration.capture();
      let data: T | undefined;
      try {
        data = await untrack(() =>
          flow.task('document.load', (span) => {
            span.setAttr('doc.type', props.entityType);
            span.setAttr('document.id', documentId);
            span.setAttr('doc.session_retry', attempt);
            return props.load(documentId, span);
          })
        );
      } catch (error) {
        if (cacheSessionGeneration.isCurrent(generation)) throw error;
      }
      // A disposed or revoked view must not publish its late result or recover.
      if (superseded()) {
        release(data);
        return undefined;
      }
      if (!cacheSessionGeneration.isCurrent(generation)) {
        release(data);
        if (attempt > 0) throw new StaleCacheAuthorityError();
        // A cold load can overlap local retirement. Retry once from identity,
        // after local cleanup, with fresh metadata and authorization credentials.
        if (!(await recover())) return undefined;
        continue;
      }
      current = data;
      return data ? { data, generation, attempt, request } : undefined;
    }
    throw new StaleCacheAuthorityError();
  };
  const unload = () => {
    latestLoad++;
    const previous = current;
    current = undefined;
    mutate(undefined);
    release(previous);
  };
  onCleanup(() => {
    unmounted = true;
    release(current);
  });
  const [document, { refetch, mutate }] = createResource(
    () => props.documentId,
    load
  );
  usePending('document.resource', () => document.loading);
  // Counts and records the open once per loaded document; access changes and
  // retries reload the same document without reopening it. A load cut short by
  // revoked access is ready without a document and is not an open.
  let trackedDocumentId: string | undefined;
  createEffect(() => {
    if (document.state !== 'ready' || props.recordsOpen === false) return;
    const publication = document.latest;
    if (publication === undefined) return;
    if (
      !untrack(() => cacheSessionGeneration.isCurrent(publication.generation))
    )
      return;
    const documentId = props.documentId;
    if (trackedDocumentId === documentId) return;
    trackedDocumentId = documentId;
    trackOpen(documentId, props.entityType, authenticated);
    analytics.pageView(props.entityType);
    analytics.track('open_entity', {
      entityType: props.entityType,
      entityId: documentId,
    });
  });
  const reload = () => {
    // Dispose the old editor and its sync source before loading a new token.
    unload();
    fireAndForget(refetch(), 'drive-view');
  };
  const sharedAccess = useSharedAccessUpdates(
    () => shareEntity('document', props.documentId),
    (level) => {
      if (level === null) {
        unload();
        return;
      }
      const loaded =
        document.state === 'ready' ? document.latest?.data : undefined;
      if (loaded?.userAccessLevel !== level) reload();
    }
  );
  const accessDenied = () => {
    if (sharedAccess() === null) return true;
    const error = toEntityLoadError(document.error);
    return error === 'UNAUTHORIZED' || error === 'FORBIDDEN';
  };

  return (
    <Suspense fallback={<FileDetailBodyState label={props.label} />}>
      <Switch>
        <Match when={accessDenied()}>
          <DocumentAccessDenied
            documentId={props.documentId}
            onAccessGranted={() => {
              if (document.error) reload();
            }}
          />
        </Match>
        <Match when={isPreviewPending(document.error)}>
          {unavailableHeader?.()}
          <PreviewPendingPanel
            documentId={props.documentId}
            onRetry={() => fireAndForget(refetch(), 'drive-view')}
          />
        </Match>
        <Match when={isPreviewFailed(document.error)}>
          {unavailableHeader?.()}
          <PreviewFailedPanel documentId={props.documentId} />
        </Match>
        <Match when={document.error}>
          {(error) => (
            <>
              {unavailableHeader?.()}
              <FileDetailBodyState
                label={props.label}
                downloadDocumentId={downloadDocumentId()}
                error={error()}
                onRetry={() => fireAndForget(refetch(), 'drive-view')}
              />
            </>
          )}
        </Match>
        <Match when={document()} keyed>
          {(publication) => {
            const data = publication.data;
            if (
              !untrack(() =>
                cacheSessionGeneration.isCurrent(publication.generation)
              )
            ) {
              release(data);
              if (current === data) current = undefined;
              if (!unmounted && publication.request === latestLoad)
                fireAndForget(refetch(publication.attempt + 1), 'drive-view');
              return null;
            }
            handedToViewer.add(data);
            // Runs after this content, and the editor it renders, is disposed.
            onCleanup(() => release(data));
            return (
              <ErrorBoundary
                fallback={(error, reset) => {
                  // A failed load is already on its `document.load` span.
                  Telemetry.error(error, {
                    surface: 'file-detail',
                    'doc.type': props.entityType,
                    'document.id': props.documentId,
                  });
                  return (
                    <>
                      {unavailableHeader?.()}
                      <FileDetailBodyState
                        label={props.label}
                        downloadDocumentId={downloadDocumentId()}
                        error={error}
                        onRetry={reset}
                      />
                    </>
                  );
                }}
              >
                {/* The header is this file's: a file view inside it keeps its own. */}
                <UnavailableHeaderContext.Provider value={undefined}>
                  {props.children(data)}
                </UnavailableHeaderContext.Provider>
              </ErrorBoundary>
            );
          }}
        </Match>
      </Switch>
    </Suspense>
  );
}
