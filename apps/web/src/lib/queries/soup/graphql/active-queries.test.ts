import type { QueryRevalidation } from '@graphql-cache/exchange/optimistic';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { queryClient } from '@queries/client';
import { type Client, gql } from '@urql/core';
import { describe, expect, it, onTestFinished, vi } from 'vitest';
import { soupKeys } from '../keys';
import { refreshPropertyQueries } from '../property-queries';

import {
  type GraphqlSoupRefreshOutcome,
  getActiveGraphqlSoupRevalidations,
  refreshActiveGraphqlSoupFirstPages,
  refreshActiveGraphqlSoupQueries,
  registerActiveGraphqlSoupQuery,
  registerGraphqlSoupRevalidations,
} from './active-queries';
import { soupInitialOf, soupInputFilters } from './input-readers';
import { recoverActiveGraphqlSoupQueries } from './recover-queries';

vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return { queryClient: new QueryClient() };
});

function register(query: Parameters<typeof registerActiveGraphqlSoupQuery>[0]) {
  const unregister = registerActiveGraphqlSoupQuery(query);
  onTestFinished(unregister);
  return unregister;
}

describe('active GraphQL Soup queries', () => {
  it('acknowledges the scope actually dispatched when recovery queued behind a read', async () => {
    vi.useFakeTimers();
    onTestFinished(() => {
      vi.useRealTimers();
    });
    const earlier = Promise.withResolvers<void>();
    const wrongScope = Promise.withResolvers<void>();
    let scope = 'original';
    const dispatched: string[] = [];
    register({
      isEnabled: () => true,
      input: () => ({ scope }),
      refresh: async () => {
        dispatched.push(scope);
        if (dispatched.length === 1) await earlier.promise;
        if (dispatched.length === 2) await wrongScope.promise;
      },
    });
    const initial = refreshActiveGraphqlSoupQueries();
    const ready = recoverActiveGraphqlSoupQueries();
    scope = 'changed';
    earlier.resolve();
    await initial;
    await vi.advanceTimersByTimeAsync(0);
    expect(dispatched).toEqual(['original', 'changed']);

    scope = 'original';
    wrongScope.resolve();
    await vi.advanceTimersByTimeAsync(1000);
    await expect(ready).resolves.toBe(true);
    expect(dispatched).toEqual(['original', 'changed', 'original']);
  });

  it('credits recovery for a shared follow-up queued by a best-effort read', async () => {
    vi.useFakeTimers();
    onTestFinished(() => {
      vi.useRealTimers();
    });
    const earlier = Promise.withResolvers<void>();
    const refresh = vi.fn(async () => {}).mockReturnValueOnce(earlier.promise);
    register({ isEnabled: () => true, refresh });
    const initial = refreshActiveGraphqlSoupQueries();
    const followUp = refreshActiveGraphqlSoupQueries();
    const ready = recoverActiveGraphqlSoupQueries();
    earlier.resolve();
    await Promise.all([initial, followUp]);
    await vi.advanceTimersByTimeAsync(1000);
    await expect(ready).resolves.toBe(true);
    expect(refresh).toHaveBeenCalledTimes(2);
  });

  it('retries failed readers and includes newly enabled readers without rereading successes', async () => {
    vi.useFakeTimers();
    const consoleError = vi
      .spyOn(console, 'error')
      .mockImplementation(() => {});
    onTestFinished(() => {
      consoleError.mockRestore();
      vi.useRealTimers();
    });
    const successful = vi.fn(async () => {});
    const retried = vi
      .fn(async () => {})
      .mockRejectedValueOnce(new Error('offline'));
    const newlyEnabled = vi.fn(async () => {});
    const changed = vi.fn(async () => {});
    let enabled = false;
    let scope = 'original';
    register({ isEnabled: () => true, refresh: successful });
    register({ isEnabled: () => true, refresh: retried });
    register({ isEnabled: () => enabled, refresh: newlyEnabled });
    register({
      isEnabled: () => true,
      refresh: changed,
      input: () => ({ scope }),
    });
    const ready = recoverActiveGraphqlSoupQueries();
    await vi.advanceTimersByTimeAsync(0);
    expect(successful).toHaveBeenCalledOnce();
    expect(newlyEnabled).not.toHaveBeenCalled();
    expect(changed).toHaveBeenCalledOnce();

    enabled = true;
    scope = 'changed';
    await vi.advanceTimersByTimeAsync(1000);
    await expect(ready).resolves.toBe(true);
    expect(successful).toHaveBeenCalledOnce();
    expect(retried).toHaveBeenCalledTimes(2);
    expect(newlyEnabled).toHaveBeenCalledOnce();
    expect(changed).toHaveBeenCalledTimes(2);
  });

  it('drops a recovery read queued by a retired session', async () => {
    const pending = Promise.withResolvers<void>();
    const refresh = vi.fn(() => pending.promise);
    register({ isEnabled: () => true, refresh });
    const first = refreshActiveGraphqlSoupQueries();
    const second = expect(
      refreshActiveGraphqlSoupQueries({ throwOnError: true })
    ).rejects.toThrow('revalidation did not succeed');
    await cacheSessionGeneration.transition(async () => {});
    pending.resolve();
    await Promise.all([first, second]);
    expect(refresh).toHaveBeenCalledOnce();
  });

  it('snapshots and deduplicates live descriptors, excluding disabled and unmounted readers', () => {
    const document = gql`query Soup($input: SoupInput!) { soup(input: $input) { nextCursor } }`;
    const initial = { document, variables: { input: { initial: {} } } };
    const continuation = { document, variables: { input: { cursor: 'next' } } };
    let enabled = true;
    let pages: QueryRevalidation[] = [initial];
    const unregister = registerGraphqlSoupRevalidations(() =>
      enabled ? pages : []
    );
    const unregisterDuplicate = registerGraphqlSoupRevalidations(() => [
      initial,
    ]);
    onTestFinished(unregister);
    onTestFinished(unregisterDuplicate);

    expect(getActiveGraphqlSoupRevalidations()).toEqual([initial]);
    pages = [initial, continuation];
    expect(getActiveGraphqlSoupRevalidations()).toEqual([
      initial,
      continuation,
    ]);
    enabled = false;
    expect(getActiveGraphqlSoupRevalidations()).toEqual([initial]);
    unregisterDuplicate();
    expect(getActiveGraphqlSoupRevalidations()).toEqual([]);
    enabled = true;
    unregister();
    expect(getActiveGraphqlSoupRevalidations()).toEqual([]);
  });

  it('keeps channel descriptors scoped to the owning client before deduplication', () => {
    const first = { query: vi.fn() } as unknown as Client;
    const second = { query: vi.fn() } as unknown as Client;
    const descriptor = { document: gql`query Channel { id }`, variables: {} };
    onTestFinished(
      registerGraphqlSoupRevalidations(
        () => [descriptor],
        () => first
      )
    );
    expect(getActiveGraphqlSoupRevalidations(first)).toEqual([descriptor]);
    expect(getActiveGraphqlSoupRevalidations(second)).toEqual([]);
    onTestFinished(
      registerGraphqlSoupRevalidations(
        () => [descriptor],
        () => second
      )
    );
    expect(getActiveGraphqlSoupRevalidations(second)).toEqual([descriptor]);
    expect(getActiveGraphqlSoupRevalidations()).toEqual([descriptor]);
  });

  it('uses the initial filters to scope continuations and skips maintained readers', () => {
    const document = gql`query Soup($cursor: String) { soup(cursor: $cursor) { nextCursor } }`;
    const contact = { document, variables: { cursor: 'contact' } };
    const company = { document, variables: { cursor: 'company' } };
    const maintained = { document, variables: { cursor: 'maintained' } };
    for (const [descriptor, hasContacts, cacheMaintained] of [
      [contact, true, false],
      [company, false, false],
      [maintained, true, true],
    ] as const)
      onTestFinished(
        registerGraphqlSoupRevalidations(
          () => [descriptor],
          undefined,
          () => cacheMaintained,
          () => hasContacts
        )
      );
    expect(
      getActiveGraphqlSoupRevalidations(undefined, {
        unmaintainedOnly: true,
        where: (filters) => filters === true,
      })
    ).toEqual([contact]);
  });

  it('coalesces refreshes requested while one is in flight into one follow-up', async () => {
    const settle: Array<() => void> = [];
    const refresh = vi.fn(
      () => new Promise<void>((resolve) => settle.push(resolve))
    );
    register({ isEnabled: () => true, refresh });
    const first = refreshActiveGraphqlSoupQueries();
    const second = refreshActiveGraphqlSoupQueries();
    const third = refreshActiveGraphqlSoupQueries();
    expect(refresh).toHaveBeenCalledOnce();
    settle[0]!();
    await first;
    await vi.waitFor(() => expect(refresh).toHaveBeenCalledTimes(2));
    settle[1]!();
    await Promise.all([second, third]);
    expect(refresh).toHaveBeenCalledTimes(2);
    const fourth = refreshActiveGraphqlSoupQueries();
    expect(refresh).toHaveBeenCalledTimes(3);
    settle[2]!();
    await fourth;
  });

  it('keeps the action trace when a refresh waits behind another read', async () => {
    const settle: Array<() => void> = [];
    const refresh = vi.fn(
      (_trace?: unknown) => new Promise<void>((resolve) => settle.push(resolve))
    );
    const run = vi.fn();
    const trace = {
      run<T>(operation: () => T): T {
        run();
        return operation();
      },
    };
    register({ isEnabled: () => true, refresh });
    const first = refreshActiveGraphqlSoupQueries();
    const untracedFollowUp = refreshActiveGraphqlSoupQueries();
    const recovery = refreshActiveGraphqlSoupQueries({ trace });
    expect(run).not.toHaveBeenCalled();
    settle[0]!();
    await first;
    await vi.waitFor(() => expect(refresh).toHaveBeenLastCalledWith(trace));
    expect(run).toHaveBeenCalledOnce();
    settle[1]!();
    await Promise.all([untracedFollowUp, recovery]);
  });

  it('strict revalidation fails until every enabled reader succeeds', async () => {
    const consoleError = vi
      .spyOn(console, 'error')
      .mockImplementation(() => {});
    onTestFinished(() => consoleError.mockRestore());
    const failure = vi
      .fn()
      .mockRejectedValueOnce(new Error('offline'))
      .mockResolvedValue(undefined);
    const success = vi.fn(async () => undefined);
    register({ isEnabled: () => true, refresh: failure });
    register({ isEnabled: () => true, refresh: success });
    await expect(
      refreshActiveGraphqlSoupQueries({ throwOnError: true })
    ).rejects.toThrow('every active query');
    expect(success).toHaveBeenCalledOnce();
    await expect(
      refreshActiveGraphqlSoupQueries({ throwOnError: true })
    ).resolves.toBeUndefined();
    expect(success).toHaveBeenCalledTimes(2);
  });

  it('strict revalidation ignores disabled readers', async () => {
    const disabled = vi.fn(async () => {
      throw new Error('must not run');
    });
    register({ isEnabled: () => false, refresh: disabled });
    await expect(
      refreshActiveGraphqlSoupQueries({ throwOnError: true })
    ).resolves.toBeUndefined();
    expect(disabled).not.toHaveBeenCalled();
  });

  it('strict revalidation fails while a reader that went unanswered reads again', async () => {
    let enabled = true;
    const stopped = vi.fn(async (): Promise<GraphqlSoupRefreshOutcome> => {
      // It stopped before the server answered, and resumed.
      enabled = false;
      enabled = true;
      return 'unanswered';
    });
    const answered = vi.fn(async () => 'answered' as const);
    register({ isEnabled: () => enabled, refresh: stopped });
    register({ isEnabled: () => true, refresh: answered });
    await expect(
      refreshActiveGraphqlSoupQueries({ throwOnError: true })
    ).rejects.toThrow('every active query');
    expect(answered).toHaveBeenCalledOnce();
    stopped.mockResolvedValueOnce('answered');
    await expect(
      refreshActiveGraphqlSoupQueries({ throwOnError: true })
    ).resolves.toBeUndefined();
  });

  it('strict revalidation does not wait for a reader still stopped', async () => {
    let enabled = true;
    register({
      isEnabled: () => enabled,
      refresh: async () => {
        enabled = false;
        return 'unanswered';
      },
    });
    await expect(
      refreshActiveGraphqlSoupQueries({ throwOnError: true })
    ).resolves.toBeUndefined();
  });

  it('does not claim success for a reader registered during a refresh', async () => {
    let finish!: () => void;
    const firstPass = new Promise<void>((resolve) => {
      finish = resolve;
    });
    register({ isEnabled: () => true, refresh: () => firstPass });
    const refreshed = expect(
      refreshActiveGraphqlSoupQueries({ throwOnError: true })
    ).rejects.toThrow('every active query');
    const newReader = vi.fn(async () => undefined);
    register({ isEnabled: () => true, refresh: newReader });
    finish();
    await refreshed;
    expect(newReader).not.toHaveBeenCalled();
    await expect(
      refreshActiveGraphqlSoupQueries({ throwOnError: true })
    ).resolves.toBeUndefined();
    expect(newReader).toHaveBeenCalledOnce();
  });

  it('a failing reader which unmounts no longer blocks strict completion', async () => {
    const consoleError = vi
      .spyOn(console, 'error')
      .mockImplementation(() => {});
    onTestFinished(() => consoleError.mockRestore());
    let fail!: (error: Error) => void;
    const pending = new Promise<void>((_resolve, reject) => {
      fail = reject;
    });
    const unregister = register({
      isEnabled: () => true,
      refresh: () => pending,
    });
    const result = refreshActiveGraphqlSoupQueries({ throwOnError: true });
    unregister();
    fail(new Error('unmounted'));
    await expect(result).resolves.toBeUndefined();
  });

  it('refreshes only enabled registered queries', async () => {
    const enabledRefresh = vi.fn(async () => undefined);
    const disabledRefresh = vi.fn(async () => undefined);
    const unregisterEnabled = registerActiveGraphqlSoupQuery({
      isEnabled: () => true,
      refresh: enabledRefresh,
    });
    const unregisterDisabled = registerActiveGraphqlSoupQuery({
      isEnabled: () => false,
      refresh: disabledRefresh,
    });

    await refreshActiveGraphqlSoupQueries();

    expect(enabledRefresh).toHaveBeenCalledOnce();
    expect(disabledRefresh).not.toHaveBeenCalled();

    unregisterEnabled();
    unregisterDisabled();
  });

  it('stops refreshing a query after it unregisters', async () => {
    const refresh = vi.fn(async () => undefined);
    const unregister = registerActiveGraphqlSoupQuery({
      isEnabled: () => true,
      refresh,
    });
    unregister();

    await refreshActiveGraphqlSoupQueries();

    expect(refresh).not.toHaveBeenCalled();
  });

  it('isolates refresh failures so other active queries still refresh', async () => {
    const error = new Error('refresh failed');
    const consoleError = vi
      .spyOn(console, 'error')
      .mockImplementation(() => {});
    const unregisterFailure = registerActiveGraphqlSoupQuery({
      isEnabled: () => true,
      refresh: vi.fn(async () => {
        throw error;
      }),
    });
    const successfulRefresh = vi.fn(async () => undefined);
    const unregisterSuccess = registerActiveGraphqlSoupQuery({
      isEnabled: () => true,
      refresh: successfulRefresh,
    });

    await refreshActiveGraphqlSoupQueries();

    expect(successfulRefresh).toHaveBeenCalledOnce();
    expect(consoleError).toHaveBeenCalledWith(
      '[graphql-soup] failed to refresh active query',
      error
    );

    unregisterFailure();
    unregisterSuccess();
    consoleError.mockRestore();
  });
  it('limits a scoped refresh to readers whose input matches', async () => {
    const scoped = vi.fn(async () => {});
    const other = vi.fn(async () => {});
    const unbodied = vi.fn(async () => {});
    register({
      isEnabled: () => true,
      refresh: scoped,
      input: () => ({
        initial: { filters: { crmAssociation: { companyId: 'c' } } },
      }),
    });
    register({
      isEnabled: () => true,
      refresh: other,
      input: () => ({ initial: { filters: {} } }),
    });
    register({ isEnabled: () => true, refresh: unbodied });

    await refreshActiveGraphqlSoupQueries({
      where: (input) => soupInputFilters(input)?.crmAssociation != null,
    });
    expect(scoped).toHaveBeenCalledOnce();
    expect(other).not.toHaveBeenCalled();
    expect(unbodied).not.toHaveBeenCalled();
  });

  it('skips lists the cache maintains when only the others need a read', async () => {
    const maintained = vi.fn(async () => {});
    const grouped = vi.fn(async () => {});
    let current = true;
    register({
      isEnabled: () => true,
      refresh: maintained,
      cacheMaintained: () => current,
    });
    register({ isEnabled: () => true, refresh: grouped });

    await refreshActiveGraphqlSoupQueries({ unmaintainedOnly: true });
    expect(maintained).not.toHaveBeenCalled();
    expect(grouped).toHaveBeenCalledOnce();

    // A list whose local evaluation stopped working reads the server again.
    current = false;
    await refreshActiveGraphqlSoupQueries({ unmaintainedOnly: true });
    expect(maintained).toHaveBeenCalledOnce();

    // Without the option every list is read, as for writes the cache lacks.
    current = true;
    await refreshActiveGraphqlSoupQueries();
    expect(maintained).toHaveBeenCalledTimes(2);
  });

  it('leaves maintained pages out of the revalidations a write carries', () => {
    const document = gql`query Soup($input: SoupInput!) { soup(input: $input) { nextCursor } }`;
    const mail = { document, variables: { input: { initial: { mail: 1 } } } };
    const grouped = { document, variables: { input: { initial: { g: 1 } } } };
    onTestFinished(
      registerGraphqlSoupRevalidations(
        () => [mail],
        undefined,
        () => true
      )
    );
    onTestFinished(registerGraphqlSoupRevalidations(() => [grouped]));

    expect(
      getActiveGraphqlSoupRevalidations(undefined, { unmaintainedOnly: true })
    ).toEqual([grouped]);
    expect(getActiveGraphqlSoupRevalidations()).toEqual([mail, grouped]);
  });
});

it.each([undefined, SYSTEM_PROPERTY_IDS.DUE_DATE])(
  'refreshes due-date sorting without a property filter after a date edit (%s)',
  async (definitionId) => {
    onTestFinished(() => queryClient.clear());
    const taskFilter = {
      documentFilter: { literal: { subType: 'TASK' as const } },
    };
    const dueKey = soupKeys.recentlyViewed({
      sortMethod: 'PROPERTY',
      sortPropertyDefinitionId: SYSTEM_PROPERTY_IDS.DUE_DATE,
      filters: taskFilter,
    }).queryKey;
    const ordinaryKey = soupKeys.recentlyViewed({
      sortMethod: 'UPDATED_AT',
      filters: taskFilter,
    }).queryKey;
    queryClient.setQueryData(dueKey, []);
    queryClient.setQueryData(ordinaryKey, []);
    const dueRefresh = vi.fn(async () => {});
    const ordinaryRefresh = vi.fn(async () => {});
    register({
      isEnabled: () => true,
      refresh: dueRefresh,
      input: () => ({
        initial: {
          sortMethod: 'PROPERTY',
          sortPropertyDefinitionId: SYSTEM_PROPERTY_IDS.DUE_DATE,
        },
      }),
    });
    register({
      isEnabled: () => true,
      refresh: ordinaryRefresh,
      input: () => ({ initial: { sortMethod: 'UPDATED_AT' } }),
    });

    await refreshPropertyQueries(definitionId);

    expect(queryClient.getQueryState(dueKey)?.isInvalidated).toBe(true);
    expect(queryClient.getQueryState(ordinaryKey)?.isInvalidated).toBe(false);
    expect(dueRefresh).toHaveBeenCalledOnce();
    expect(ordinaryRefresh).not.toHaveBeenCalled();
  }
);

it('matches selected sort/group definitions and date predicates, not ordinary option filters', async () => {
  onTestFinished(() => queryClient.clear());
  const id = SYSTEM_PROPERTY_IDS.STATUS;
  const property = (literal: object) => ({
    initial: { filters: { propertiesFilter: literal } },
  });
  const matching = [
    { initial: { sortMethod: 'PROPERTY', sortPropertyDefinitionId: id } },
    { initial: { groupBy: { field: 'PROPERTY', propertyDefinitionId: id } } },
    property({
      not: { literal: { propertyDefinitionId: id, value: { dateRange: {} } } },
    }),
    property({
      literal: {
        propertyDefinitionId: id,
        value: { dateRange: { start: '2026-01-01T00:00:00Z' } },
      },
    }),
  ].map((input) => {
    const refresh = vi.fn(async () => {});
    register({ isEnabled: () => true, refresh, input: () => input });
    return refresh;
  });
  const unrelated = [
    property({
      literal: { propertyDefinitionId: id, value: { selectOption: 'option' } },
    }),
    property({
      literal: { propertyDefinitionId: id, value: { entityRef: 'user' } },
    }),
    {
      initial: {
        sortMethod: 'PROPERTY',
        sortPropertyDefinitionId: `${id}-other`,
      },
    },
    {
      initial: {
        groupBy: { field: 'PROPERTY', propertyDefinitionId: `${id}-other` },
      },
    },
  ].map((input) => {
    const refresh = vi.fn(async () => {});
    register({ isEnabled: () => true, refresh, input: () => input });
    return refresh;
  });
  await refreshPropertyQueries(id);
  for (const refresh of matching) expect(refresh).toHaveBeenCalledOnce();
  for (const refresh of unrelated) expect(refresh).not.toHaveBeenCalled();
  await refreshPropertyQueries();
  expect(unrelated[2]).toHaveBeenCalledOnce();
  expect(unrelated[3]).toHaveBeenCalledOnce();
  expect(unrelated[0]).not.toHaveBeenCalled();
  expect(unrelated[1]).not.toHaveBeenCalled();
});

describe('refreshActiveGraphqlSoupFirstPages', () => {
  it('reads the first page of the matching mounted lists and counts the reads that failed', async () => {
    const trace = { run: <T>(work: () => T) => work() };
    const mail = (initial: object) => ({
      initial: { emailView: 'INBOX', ...initial },
    });
    const read = vi.fn(async () => true);
    const failing = vi.fn(async (): Promise<boolean> => {
      throw new Error('offline');
    });
    const grouped = vi.fn(async () => false);
    const unmatched = vi.fn(async () => true);
    const disabled = vi.fn(async () => true);
    const refresh = vi.fn(async () => {});
    register({
      isEnabled: () => true,
      refresh,
      input: () => mail({}),
      refreshFirstPage: read,
    });
    register({
      isEnabled: () => true,
      refresh,
      input: () => mail({}),
      refreshFirstPage: failing,
    });
    register({
      isEnabled: () => true,
      refresh,
      input: () => mail({}),
      refreshFirstPage: grouped,
    });
    register({
      isEnabled: () => true,
      refresh,
      input: () => ({ initial: {} }),
      refreshFirstPage: unmatched,
    });
    register({
      isEnabled: () => false,
      refresh,
      input: () => mail({}),
      refreshFirstPage: disabled,
    });
    const consoleError = vi
      .spyOn(console, 'error')
      .mockImplementation(() => {});
    onTestFinished(() => consoleError.mockRestore());

    const outcome = await refreshActiveGraphqlSoupFirstPages(
      (input) => soupInitialOf(input)?.emailView !== undefined,
      trace
    );

    expect(outcome).toEqual({ read: 2, failed: 1 });
    for (const list of [read, failing, grouped])
      expect(list).toHaveBeenCalledWith(trace, undefined);
    for (const list of [unmatched, disabled])
      expect(list).not.toHaveBeenCalled();
    expect(refresh).not.toHaveBeenCalled();
  });
});
