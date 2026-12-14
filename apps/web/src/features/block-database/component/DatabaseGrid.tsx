import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import type { DatabaseView } from '@service-storage/generated/schemas/databaseView';
import type { TableDetail } from '@service-storage/generated/schemas/tableDetail';
import { createMemo, type JSX, Show, Suspense } from 'solid-js';
import { RecordsSkeleton } from '../../database/components/database-load-state';
import { ColumnUsageContext } from '../../database/context/column-usage';
import { DatabaseProvider } from '../../database/context/database';
import { OptionEditingContext } from '../../database/context/option-editing';
import type { DatabaseRelatedDestination } from '../../database/core/database-relations';
import type { ViewChange } from '../../database/core/view-state';
import type { DatabaseRecordsActions } from '../../database/primitives/record-actions';
import { DatabaseRecords } from '../../database/views/database-records';
import type { DatabaseRecordsViewProps } from '../../database/views/database-records-view';
import { useDatabaseEditor } from '../../database-v2/primitives/database-editor';
import { DatabaseRecordsV2 } from '../../database-v2/views/database-records-v2';
import type { DatabaseGridHost } from '../primitives/track-query-runs';
import type { DatabaseSchemaSource } from '../queries/database-subscription';
import { APP_ENTITY_PROPERTY_HOST } from '../queries/entity-property-definitions';
import { DatabaseGridSkeleton } from './DatabaseCardSkeleton';
import { useDatabaseHostBindings } from './database-host-bindings';

export type DatabaseGridProps = {
  /** Host framing for the records area, below the toolbar. */
  contentClass?: string;
  tablePreview?: DatabaseRecordsViewProps['tablePreview'];
  databaseId: string;
  /** Whether the host read this database's schema as it opened. */
  schema: DatabaseSchemaSource;
  /** Where the grid is shown, for analytics. */
  host: DatabaseGridHost;
  table: TableDetail;
  canEdit: boolean;
  /** The view on screen: a stored one, or the table's own All records. */
  view: DatabaseView;
  stored: boolean;
  preparingView?: boolean;
  onViewChange?: (change: ViewChange) => void;
  onClearConstraints?: () => void;
  actionsRef?: (actions: DatabaseRecordsActions) => void;
  renderToolbar?: (actions: DatabaseRecordsActions) => JSX.Element;
  onOpenRelated?: (destination: DatabaseRelatedDestination) => void;
  /** Opens a clicked record somewhere else in place of the record panel; returns whether it did. */
  onOpenRecord?: (rowId: string) => boolean;
  /** Opens sharing for the parent database from the record panel, when permitted. */
  onShareDatabase?: () => void;
};

/** Production composition. A table switch owns a new query/controller lifetime. */
export function DatabaseGrid(props: DatabaseGridProps) {
  const editor = useDatabaseEditor();
  const skeleton = () =>
    props.tablePreview ? (
      <DatabaseGridSkeleton />
    ) : (
      <RecordsSkeleton
        layout={props.view.layout.kind}
        toolbar={!!props.renderToolbar}
        contentClass={props.contentClass}
      />
    );
  return (
    <Suspense fallback={skeleton()}>
      <Show when={editor() !== 'loading'} fallback={skeleton()}>
        <Show when={props.table.table.id} keyed>
          {(tableId) => (
            <TableAdapter {...props} tableId={tableId} v2={editor() === 'v2'} />
          )}
        </Show>
      </Show>
    </Suspense>
  );
}

function TableAdapter(
  props: DatabaseGridProps & { tableId: string; v2: boolean }
) {
  const canEdit = createMemo(() => props.canEdit);
  const host = useDatabaseHostBindings(props);
  return (
    <StaticMarkdownContext>
      <ColumnUsageContext.Provider value={host.columnUsage}>
        <OptionEditingContext.Provider
          value={canEdit() ? host.optionEditing : undefined}
        >
          <DatabaseProvider
            api={host.api}
            tableId={props.tableId}
            view={props.view}
            capabilities={{
              editRows: canEdit(),
              addRows: canEdit(),
              editColumns: canEdit(),
            }}
            data={host.data}
            inferNewColumns
          >
            <Show
              when={!props.v2}
              fallback={
                <DatabaseRecordsV2
                  {...host.records}
                  view={props.view}
                  contentClass={props.contentClass}
                  onViewChange={
                    !props.stored || props.canEdit
                      ? props.onViewChange
                      : undefined
                  }
                  onClearConstraints={props.onClearConstraints}
                />
              }
            >
              <DatabaseRecords
                {...host.records}
                tablePreview={props.tablePreview}
                entityPropertyHost={APP_ENTITY_PROPERTY_HOST}
                contentClass={
                  props.contentClass ??
                  'mx-4 mb-4 mt-1 rounded-xl border border-edge-muted'
                }
                view={props.view}
                stored={props.stored}
                preparingView={props.preparingView}
                onViewChange={props.onViewChange}
                onClearConstraints={props.onClearConstraints}
                onOpenRecord={props.onOpenRecord}
                actionsRef={props.actionsRef}
                renderToolbar={props.renderToolbar}
              />
            </Show>
          </DatabaseProvider>
        </OptionEditingContext.Provider>
      </ColumnUsageContext.Provider>
    </StaticMarkdownContext>
  );
}
