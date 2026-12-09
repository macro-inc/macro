import { startRestCreate } from '@queries/calendar/graphql/mutations';
import { createComputed, createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { useCreatingEventIds } from './use-creating-event-ids';

const MEETING = {
  title: 'Planning',
  time: {
    kind: 'timed' as const,
    startsAt: '2030-01-02T19:00:00Z',
    endsAt: '2030-01-02T19:30:00Z',
    timeZone: 'America/New_York',
  },
};

describe('useCreatingEventIds', () => {
  // A queued create's chip keeps its local id after it lands, until the
  // calendar reads the week again; only the landing itself frees it.
  it('holds a page’s new event until its create is answered', () => {
    const [events, setEvents] = createSignal<{ eventId: string }[]>([
      { eventId: 'event-standup' },
    ]);
    const seen: string[][] = [];
    const dispose = createRoot((dispose) => {
      const ids = useCreatingEventIds(events);
      createComputed(() => seen.push([...ids()]));
      return dispose;
    });

    const created = startRestCreate(MEETING);
    setEvents((list) => [...list, { eventId: created.event.id }]);
    created.land('event-created');
    dispose();

    expect(seen).toEqual([[], [created.event.id], []]);
  });

  it('leaves a page without the new event alone while it is created', () => {
    const [events] = createSignal([{ eventId: 'event-standup' }]);
    let runs = 0;
    const dispose = createRoot((dispose) => {
      const ids = useCreatingEventIds(events);
      createComputed(() => {
        ids();
        runs += 1;
      });
      return dispose;
    });

    const created = startRestCreate(MEETING);
    created.fail();
    dispose();

    expect(runs).toBe(1);
  });
});
