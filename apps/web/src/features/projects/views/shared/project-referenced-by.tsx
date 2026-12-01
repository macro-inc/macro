import { t } from '@app/lib/i18n';
import { SidePanel } from '@components/app/side-panel';
import { useSplitNavigationHandler } from '@core/util/useSplitNavigationHandler';
import DatabaseIcon from '@icon/system/regular/database.svg';
import FunnelIcon from '@icon/system/regular/funnel.svg';
import { Button } from '@ui/components/Button';
import { ErrorBoundary, For, type JSX, Show, Suspense } from 'solid-js';
import type { ProjectReferencesSource } from '../../context/projects-context';
import type {
  PipelineRecord,
  ProjectReference,
} from '../../core/project-reference';

/**
 * The rows that name the project in a cell, after its properties as a
 * company's References follow its own, and only when there is one or the
 * list could not be read (then with Retry). Each row
 * is the References row: the row's icon and title, with the database or
 * pipeline it lives in, since rows from several share one list.
 */
export function ProjectReferencedBy(props: {
  source: ProjectReferencesSource;
}) {
  return (
    <Show when={props.source.references().length > 0 || props.source.failed()}>
      <SidePanel.Section
        id="referenced-by"
        title={t('viewMenus.referencedBy')}
        defaultOpen
        order={2}
      >
        <Show when={props.source.failed()}>
          <div
            role="alert"
            class="flex items-center justify-between gap-2 py-1 text-xs text-ink-muted"
          >
            {t('viewMenus.referencedByFailed')}
            <Button variant="ghost" size="xs" onClick={props.source.retry}>
              {t('common.retry')}
            </Button>
          </div>
        </Show>
        <div class="flex min-w-0 flex-col">
          <For each={props.source.references()}>
            {(reference) => (
              <ReferenceRow
                reference={reference}
                recordDisplay={props.source.recordDisplay}
                onOpen={(newSplit) => props.source.open(reference, newSplit)}
              />
            )}
          </For>
        </div>
      </SidePanel.Section>
    </Show>
  );
}

function ReferenceRow(props: {
  reference: ProjectReference;
  recordDisplay: ProjectReferencesSource['recordDisplay'];
  onOpen: (newSplit: boolean) => void;
}) {
  const deal = () =>
    props.reference.kind === 'pipeline_row' && props.reference.record
      ? {
          pipelineId: props.reference.pipelineId,
          record: props.reference.record,
        }
      : undefined;
  const navigation = useSplitNavigationHandler<HTMLDivElement>((event) =>
    props.onOpen(event.shiftKey)
  );
  return (
    <div
      role="button"
      tabIndex={0}
      data-row-id={props.reference.rowId}
      class="flex min-h-8 min-w-0 items-center gap-1.5 rounded-lg py-1 text-xs leading-5 text-ink not-touch:hover:bg-hover/30 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/40 touch:min-h-[44px]"
      onMouseDown={navigation.onMouseDown}
      onClick={navigation.onClick}
      onKeyDown={(event) => {
        if (event.key !== 'Enter' && event.key !== ' ') return;
        event.preventDefault();
        props.onOpen(event.shiftKey);
      }}
    >
      <Show
        when={deal()}
        fallback={
          <RowName
            icon={
              props.reference.kind === 'pipeline_row' ? (
                <FunnelIcon class="size-4 text-ink-muted" />
              ) : (
                <DatabaseIcon class="size-4 text-ink-muted" />
              )
            }
            name={props.reference.title ?? t('viewMenus.untitledRow')}
            container={props.reference.containerName}
          />
        }
      >
        {(deal) => (
          <RecordName
            pipelineId={deal().pipelineId}
            record={deal().record}
            container={props.reference.containerName}
            display={props.recordDisplay}
          />
        )}
      </Show>
    </div>
  );
}

/**
 * A deal is named by the company or contact it is for. Its lookup never
 * suspends the panel around it.
 */
function RecordName(props: {
  pipelineId: string;
  record: PipelineRecord;
  container: string;
  display: ProjectReferencesSource['recordDisplay'];
}) {
  const pending = () => (
    <RowName
      icon={null}
      name={t('common.loading')}
      container={props.container}
    />
  );
  return (
    <ErrorBoundary fallback={pending()}>
      <Suspense fallback={pending()}>
        <ResolvedRecordName {...props} />
      </Suspense>
    </ErrorBoundary>
  );
}

function ResolvedRecordName(props: {
  pipelineId: string;
  record: PipelineRecord;
  container: string;
  display: ProjectReferencesSource['recordDisplay'];
}) {
  const display = props.display(
    () => props.pipelineId,
    () => props.record
  );
  return (
    <RowName
      icon={display.icon()}
      name={display.name() ?? t('common.loading')}
      container={props.container}
    />
  );
}

function RowName(props: {
  icon: JSX.Element;
  name: string;
  container: string;
}) {
  return (
    <>
      <span class="flex size-4 shrink-0 items-center justify-center">
        {props.icon}
      </span>
      <span class="ph-no-capture min-w-0 truncate">{props.name}</span>
      <span class="ph-no-capture min-w-0 shrink truncate text-ink-muted">
        {props.container}
      </span>
    </>
  );
}
