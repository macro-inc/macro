import { createMemo, type JSX, Show } from 'solid-js';
import type { DatabaseEntityType } from '../core/column-inference';
import type { DatabaseViewColumn } from '../core/database-view';
import { cellMention, cellTitle, type DatabaseRow } from '../core/table';

/**
 * A row's name as `column` shows it: the name of the company, person or other
 * entity it holds, which only the host's renderer knows, or else its text.
 */
export function RowName(props: {
  row: DatabaseRow;
  column: DatabaseViewColumn | undefined;
  renderMentionValue?: (id: string, type: DatabaseEntityType) => JSX.Element;
}) {
  // Refreshes rebuild row objects; only another entity may remount its name.
  const mention = createMemo(
    () => cellMention(props.row, props.column),
    undefined,
    {
      equals: (previous, next) =>
        previous?.id === next?.id && previous?.entityType === next?.entityType,
    }
  );

  return (
    <Show
      when={props.renderMentionValue && mention()}
      keyed
      fallback={cellTitle(props.row, props.column)}
    >
      {(shown) => props.renderMentionValue?.(shown.id, shown.entityType)}
    </Show>
  );
}
