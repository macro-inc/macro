import { Show } from 'solid-js';
import {
  ActivityRowDetail,
  ActivityTimelineRow as ActivityTimelineRowView,
} from '../components/activity-timeline-row';
import {
  changeWithValues,
  PropertyChangeValues,
} from '../components/property-change';
import {
  type OpenEntityTarget,
  useActivityContext,
} from '../context/activity-context';
import { entryAction, entryHead, type FeedEntry } from '../core/collapse-runs';
import type { RailEnds } from '../core/feed-rows';
import { createEntityOpener } from '../primitives/entity-opener';

/**
 * Feed and tool row: presentational chrome plus the entity mention. Pass
 * `onOpen` to make the row click-to-open; leave it out for inert rows.
 * `valuesBelow` lists a property change's values under the line, for a
 * line too narrow to hold them and the record.
 */
export function ActivityTimelineRow(props: {
  entry: FeedEntry;
  actorName?: string;
  showActor?: boolean;
  rail?: RailEnds;
  valuesBelow?: boolean;
  onOpen?: (target: OpenEntityTarget) => void;
}) {
  const context = useActivityContext();
  const head = () => entryHead(props.entry);
  const opener = createEntityOpener(
    context,
    () => head().entityId,
    () => head().entityType,
    props.onOpen
  );
  const definition = context.propertyDefinition(() => {
    const action = entryAction(props.entry);
    return action.kind === 'property-changed' ? action.property : undefined;
  });

  const valuesBelow = () =>
    props.valuesBelow
      ? changeWithValues(entryAction(props.entry), definition())
      : undefined;

  return (
    <>
      <ActivityTimelineRowView
        entry={props.entry}
        actorName={props.actorName}
        showActor={props.showActor}
        rail={props.rail}
        display={opener()?.display}
        rowProps={opener()?.handlers}
        propertyDefinition={definition()}
        propertyValuesBelow={valuesBelow() !== undefined}
      />
      <Show when={valuesBelow()}>
        {(change) => (
          <ActivityRowDetail
            railBelow={props.rail?.below ?? false}
            contentProps={opener()?.handlers}
          >
            <PropertyChangeValues action={change()} definition={definition()} />
          </ActivityRowDetail>
        )}
      </Show>
    </>
  );
}
