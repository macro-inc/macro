import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { ThrownResultError } from '@core/util/result';
import { storageServiceClient } from '@service-storage/client';
import { AsyncBatcher } from '@tanstack/pacer';
import { useQueries } from '@tanstack/solid-query';
import { type Accessor, createMemo } from 'solid-js';
import { calendarKeys } from './keys';

type AvailabilityRange = { start: Date; end: Date };

/** The availability endpoint answers for at most this many people. */
export const MAX_AVAILABILITY_PEOPLE = 100;
/** People asked for within this window share one request. */
const BATCH_WAIT_MS = 10;
/** A person's answer for a range is reused this long before it's asked again. */
const PERSON_BUSY_STALE_MS = 60_000;
/** An unused answer is kept this long, so reopening the picker is instant. */
const PERSON_BUSY_GC_MS = 5 * 60_000;

/** Busy over the range; `undefined` when the endpoint didn't report them. */
type PersonBusy = { personId: string; busy: boolean | undefined };

type PersonRequest = {
  viewerId: string;
  start: string;
  end: string;
  personId: string;
};

type Pending = {
  resolve: (answer: PersonBusy) => void;
  reject: (error: Error) => void;
};

const requestKey = (request: PersonRequest) =>
  `${request.viewerId}|${request.start}|${request.end}|${request.personId}`;
const rangeKey = (request: PersonRequest) =>
  `${request.viewerId}|${request.start}|${request.end}`;

/**
 * Collects the people asked for in the same moment into one availability
 * request per range, then answers each person's own query.
 */
class PersonBusyLoader {
  private pending = new Map<string, Pending[]>();

  private batcher = new AsyncBatcher<PersonRequest>(
    async (requests) => {
      const groups = new Map<string, PersonRequest[]>();
      for (const request of requests) {
        const key = rangeKey(request);
        groups.set(key, [...(groups.get(key) ?? []), request]);
      }
      await Promise.all(
        [...groups.values()].map((group) => this.loadRange(group))
      );
    },
    {
      wait: BATCH_WAIT_MS,
      maxSize: MAX_AVAILABILITY_PEOPLE,
      throwOnError: false,
    }
  );

  private take(request: PersonRequest) {
    const key = requestKey(request);
    const waiting = this.pending.get(key) ?? [];
    this.pending.delete(key);
    return waiting;
  }

  private async loadRange(group: PersonRequest[]) {
    const [first] = group;
    if (!first) return;
    const result = await storageServiceClient.getTeamAvailability({
      start: first.start,
      end: first.end,
      userIds: group.map((request) => request.personId),
    });
    if (result.isErr()) {
      const error = new ThrownResultError(result.error);
      for (const request of group)
        for (const waiting of this.take(request)) waiting.reject(error);
      return;
    }
    const members = new Map(
      result.value.members.map((member) => [
        member.userId,
        member.busy.length > 0,
      ])
    );
    for (const request of group) {
      const answer = {
        personId: request.personId,
        busy: members.get(request.personId),
      };
      for (const waiting of this.take(request)) waiting.resolve(answer);
    }
  }

  load(request: PersonRequest): Promise<PersonBusy> {
    return new Promise((resolve, reject) => {
      const key = requestKey(request);
      const waiting = this.pending.get(key);
      if (waiting) {
        waiting.push({ resolve, reject });
        return;
      }
      this.pending.set(key, [{ resolve, reject }]);
      fireAndForget(this.batcher.addItem(request), 'calendar-availability');
    });
  }
}

const PERSON_BUSY_LOADER = new PersonBusyLoader();

function personBusyOptions(
  viewerId: string | undefined,
  range: AvailabilityRange | undefined,
  personId: string
) {
  const start = range?.start.toISOString();
  const end = range?.end.toISOString();
  return {
    queryKey: calendarKeys.personAvailability(
      viewerId ?? '',
      start,
      end,
      personId
    ).queryKey,
    queryFn: () => {
      if (!viewerId || !start || !end)
        throw new Error(
          'Guest availability requires an account and date range'
        );
      return PERSON_BUSY_LOADER.load({ viewerId, start, end, personId });
    },
    enabled: Boolean(viewerId && range),
    staleTime: PERSON_BUSY_STALE_MS,
    gcTime: PERSON_BUSY_GC_MS,
    retry: false,
    refetchOnWindowFocus: false,
  };
}

/**
 * Who among `people` is busy over the draft's bounded range: one cached
 * answer per person and range, asked for in batches, so people already
 * answered keep their marks while new ones load. Unreported people stay
 * unknown, never free.
 */
export function usePeopleBusy(
  range: Accessor<AvailabilityRange | undefined>,
  people: Accessor<readonly string[]>
) {
  const viewerId = useUserId();
  const ids = createMemo(
    () => [...new Set(people())].slice(0, MAX_AVAILABILITY_PEOPLE),
    undefined,
    {
      equals: (a, b) =>
        a.length === b.length && a.every((id, index) => id === b[index]),
    }
  );
  const queries = useQueries(() => ({
    queries: ids().map((personId) =>
      personBusyOptions(viewerId(), range(), personId)
    ),
  }));
  const busyIds = createMemo(
    () =>
      new Set(
        queries.flatMap((query) =>
          query.data?.busy ? [query.data.personId] : []
        )
      )
  );
  return {
    busy: (id: string) => busyIds().has(id),
    isLoading: () => queries.some((query) => query.isLoading),
  };
}
