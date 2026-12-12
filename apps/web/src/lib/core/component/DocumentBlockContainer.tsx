import { DocumentAccessDenied } from '@app/features/access-requests/access-requests';
import { t } from '@app/lib/i18n';
import {
  NonDocumentBlockTypes,
  useBlockAliasedName,
  useBlockId,
  useBlockName,
} from '@core/block';
import { BlockContainer } from '@core/component/BlockContainer';
import { blockDataSignal } from '@core/internal/BlockLoader';
import { nativeNetworkStatus } from '@core/mobile/native-network-status';
import { blockErrorSignal, blockLoadRetrySignal } from '@core/signal/load';
import { lazyNamed } from '@core/util/lazyNamed';
import {
  type FlowProps,
  type JSX,
  Match,
  Show,
  Suspense,
  Switch,
  splitProps,
} from 'solid-js';
import Gone from './AccessErrorViews/Gone';
import NotFound from './AccessErrorViews/NotFound';
import Unauthorized from './AccessErrorViews/Unauthorized';
import { LoadErrorPanel } from './EntityLoadGate';
import { FileDisplayFailedPanel } from './FileDisplayFailedPanel';
import type { FileDisplayKind } from './file-display-copy';
import { PreviewPendingPanel } from './PreviewPendingPanel';
import { PreviewUnavailable } from './PreviewUnavailable';

const PreviewFailedPanel = lazyNamed(
  () => import('./PreviewFailedPanel'),
  'PreviewFailedPanel'
);

export function DocumentBlockContainer(
  props: FlowProps<{
    usesCenterBar?: boolean;
    title?: string;
    /** The block's content skeleton, composed to its loaded layout. */
    loadingFallback: JSX.Element;
    /** What a file the viewer couldn't read is called, e.g. "PDF". */
    fileKind?: FileDisplayKind;
    /** Whether that file offers its stored upload for download. */
    offersDownload?: boolean;
  }>
) {
  const documentId = useBlockId();
  const entityKind = useBlockAliasedName();
  const isDocument = !NonDocumentBlockTypes.includes(useBlockName());
  const blockData = blockDataSignal.get;
  const blockError = blockErrorSignal.get;
  const setLoadRetry = blockLoadRetrySignal.set;
  const retryLoad = () => setLoadRetry((count) => (count ?? 0) + 1);

  const hasBlockData = () => blockData() != null;
  const [local, others] = splitProps(props, [
    'usesCenterBar',
    'loadingFallback',
    'fileKind',
    'offersDownload',
  ]);

  const isLoading = () => !hasBlockData() && !blockError();

  return (
    <Show
      when={hasBlockData() && !blockError()}
      fallback={
        <ContainerWithTopBar {...local}>
          {/* The fallback is every non-structural failure (`INVALID`,
              `UNKNOWN`): retryable, like EntityLoadGate's LOAD_FAILED. */}
          <Switch
            fallback={
              <LoadErrorPanel
                title={t('common.documentLoadErrorTitle')}
                onRetry={retryLoad}
              />
            }
          >
            {/* An offline load with nothing to show would otherwise spin
                forever — its pending fetch resumes once connectivity
                returns, so no Retry (a second concurrent load could leak
                the first one's sync source). */}
            <Match when={isLoading() && nativeNetworkStatus() === 'offline'}>
              <LoadErrorPanel title={t('common.documentLoadErrorTitle')} />
            </Match>
            <Match when={isLoading()}>{local.loadingFallback}</Match>
            <Match when={blockError() === 'UNAUTHORIZED'}>
              <Show when={isDocument} fallback={<Unauthorized />}>
                <DocumentAccessDenied
                  documentId={documentId}
                  onAccessGranted={retryLoad}
                />
              </Show>
            </Match>
            <Match when={blockError() === 'MISSING'}>
              <NotFound />
            </Match>
            <Match when={blockError() === 'GONE'}>
              <Gone />
            </Match>
            <Match when={blockError() === 'PENDING'}>
              <PreviewUnavailable
                documentId={documentId}
                entityKind={entityKind}
              >
                <PreviewPendingPanel
                  documentId={documentId}
                  onRetry={retryLoad}
                />
              </PreviewUnavailable>
            </Match>
            <Match when={blockError() === 'FAILED'}>
              <PreviewUnavailable
                documentId={documentId}
                entityKind={entityKind}
              >
                <Suspense fallback={null}>
                  <PreviewFailedPanel documentId={documentId} />
                </Suspense>
              </PreviewUnavailable>
            </Match>
            <Match when={blockError() === 'UNREADABLE'}>
              <PreviewUnavailable
                documentId={documentId}
                entityKind={entityKind}
              >
                <FileDisplayFailedPanel
                  kind={local.fileKind ?? 'file'}
                  downloadDocumentId={
                    local.offersDownload ? documentId : undefined
                  }
                  onRetry={retryLoad}
                />
              </PreviewUnavailable>
            </Match>
          </Switch>
        </ContainerWithTopBar>
      }
    >
      <BlockContainer {...others} />
    </Show>
  );
}

function ContainerWithTopBar(props: FlowProps<{ usesCenterBar?: boolean }>) {
  return (
    <div class="relative flex flex-col grow select-none size-full">
      <div class="overflow-hidden size-full">{props.children}</div>
    </div>
  );
}
