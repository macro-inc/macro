import { usePreference } from '@app/preferences/use-preference';
import type { FilterNode } from '@core/database-sql/generated/types';
import type { DatabaseView } from '@service-storage/generated/schemas/databaseView';
import type { Accessor } from 'solid-js';
import type { ViewChange } from '../database/core/view-state';
import { allRecordsView, withoutColumn } from '../database/core/views';
import type { Pipeline } from './core/pipeline';

function filterColumns(node: FilterNode): string[] {
  if (node.kind === 'condition') return [node.column];
  return node.conditions.flatMap(filterColumns);
}

/** Personal view settings stay in this browser; named views belong to the pipeline. */
export function usePipelineViewState(
  pipeline: Pick<Pipeline, 'id' | 'tableId' | 'databaseId'>,
  storedViews: Accessor<DatabaseView[]>,
  columnIds: Accessor<readonly string[] | undefined>,
  update: (view: DatabaseView, change: ViewChange) => void
) {
  const [selectedViewId, setSelectedViewId] = usePreference<string | undefined>(
    `macro:pref:crm:pipeline-view:${pipeline.id}`,
    { default: undefined }
  );
  const [settings, setSettings] = usePreference<ViewChange>(
    `macro:pref:crm:pipeline-all-records:${pipeline.id}`,
    { default: {} }
  );
  const initial = allRecordsView({
    id: pipeline.tableId,
    database_id: pipeline.databaseId,
  });
  const selectedView = () =>
    storedViews().find((view) => view.id === selectedViewId());
  const personalView = () => {
    const columns = columnIds();
    if (!columns) return initial;
    const known = new Set(columns);
    let current = { ...initial, ...settings() };
    // Another view or editor may have deleted columns since this preference was saved.
    const referenced = [
      ...(current.query.sort ?? []).map((key) => key.column),
      ...(current.query.filter?.conditions.flatMap(filterColumns) ?? []),
      ...(current.layout.kind === 'table'
        ? current.layout.columns.map((entry) => entry.column)
        : []),
    ];
    for (const id of new Set(referenced)) {
      if (!known.has(id))
        current = withoutColumn(current, id).unwrapOr(initial);
    }
    return current;
  };
  const view = () => selectedView() ?? personalView();
  const changeView = (change: ViewChange) => {
    const stored = selectedView();
    if (stored) update(stored, change);
    else {
      // Layout controls can be ready before the pipeline's schema query.
      const current = columnIds()
        ? personalView()
        : { ...initial, ...settings() };
      setSettings({ query: current.query, layout: current.layout, ...change });
    }
  };
  return { selectedViewId, setSelectedViewId, selectedView, view, changeView };
}
