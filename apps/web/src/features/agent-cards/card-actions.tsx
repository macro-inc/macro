import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Show } from 'solid-js';
import { type CardAction, CardActionsRow } from './components/kit/actions';
import { MobileCardActions } from './views/mobile/card-actions';

export type { CardAction };

/**
 * A card's actions, the first being its main one: one row on desktop; on a
 * phone the main action and a sheet for the rest. Renders nothing without
 * actions.
 */
export function CardActions(props: {
  actions: readonly CardAction[];
  /** The card's title, naming the phone's sheet. */
  title: string;
}) {
  return (
    <Show
      when={isTouchDevice()}
      fallback={<CardActionsRow actions={props.actions} />}
    >
      <MobileCardActions actions={props.actions} title={props.title} />
    </Show>
  );
}
