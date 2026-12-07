import type { DateValue } from '@core/util/date';
import { type Accessor, batch, createMemo, createSignal, on } from 'solid-js';
import {
  isNewMessage as isNewMessagePure,
  type NewMessageCheckable,
} from './Channel/util';

export type ActivityTracker = {
  openedAt: Accessor<Date>;
  newMessagesDismissed: Accessor<boolean>;
  dismissNewMessages: () => void;
  isNewMessage: (message: NewMessageCheckable) => boolean;
  /** The visit ends, as when its background tab parks. */
  leave: () => void;
  /**
   * Starts a new visit, as when a background tab shows again: what's new is
   * counted from when the last visit ended (or a later recorded view).
   */
  resume: () => void;
};

type ActivityTrackerOptions = {
  lastViewedAt: Accessor<DateValue | undefined | null>;
  userId: Accessor<string | undefined>;
};

export function createActivityTracker(
  props: ActivityTrackerOptions
): ActivityTracker {
  const [newMessagesDismissed, setNewMessagesDismissed] =
    createSignal<boolean>(false);

  // Each visit (the open, then each return to a background tab) freezes its
  // own start and last view.
  const [visit, setVisit] = createSignal(0);
  // When the last visit ended. Its recorded view may still be in flight.
  let leftAt: Date | undefined;
  const openedChannelAt = createMemo(on(visit, () => new Date()));

  // Freeze lastViewedAt at the value present when the visit started.
  // This prevents the entry view write, which updates the activity cache, from
  // resetting viewed_at to "now" and hiding all the new-message indicators.
  const frozenLastViewedAt = createMemo<{
    visit: number;
    value: DateValue | undefined | null;
  }>((prev) => {
    const current = visit();
    if (prev?.visit === current && prev.value !== undefined) return prev;
    const viewed = props.lastViewedAt();
    const value =
      leftAt && (!viewed || new Date(viewed) < leftAt) ? leftAt : viewed;
    return { visit: current, value };
  });

  const isNewMessage = (message: NewMessageCheckable) =>
    isNewMessagePure(message, {
      dismissed: newMessagesDismissed(),
      lastViewedAt: frozenLastViewedAt().value,
      openedAt: openedChannelAt(),
      userId: props.userId(),
    });

  const dismissNewMessages = () => {
    setNewMessagesDismissed(true);
  };

  const leave = () => {
    leftAt = new Date();
  };

  const resume = () => {
    batch(() => {
      setNewMessagesDismissed(false);
      setVisit((count) => count + 1);
    });
  };

  return {
    openedAt: openedChannelAt,
    leave,
    resume,
    isNewMessage,
    newMessagesDismissed,
    dismissNewMessages,
  };
}
