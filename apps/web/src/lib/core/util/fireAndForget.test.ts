import { beforeEach, describe, expect, it, vi } from 'vitest';

const { error } = vi.hoisted(() => ({ error: vi.fn() }));

vi.mock('@macro-inc/observability', () => ({
  Telemetry: { error },
}));

import { CacheHostDisposedError } from '@graphql-cache/host/errors';
import { CacheNavigationError } from '@graphql-cache/host/navigation-error';
import { ADMITTED_ENQUEUE_UNCERTAIN_ERROR_CODE } from '@graphql-cache/protocol';
import { CombinedError } from '@urql/core';
import { fireAndForget } from './fireAndForget';

/** An admitted enqueue left uncertain, as the worker host rejects it. */
const uncertainEnqueue = (cause: Error) =>
  Object.assign(
    new Error('admitted optimistic enqueue outcome is uncertain', { cause }),
    {
      errorCode: ADMITTED_ENQUEUE_UNCERTAIN_ERROR_CODE,
    }
  );

describe('fireAndForget', () => {
  beforeEach(() => {
    error.mockClear();
  });

  it('reports a rejection under the surface', async () => {
    const failure = new Error('boom');
    fireAndForget(Promise.reject(failure), 'test-surface');
    await vi.waitFor(() => {
      expect(error).toHaveBeenCalledWith(failure, { surface: 'test-surface' });
    });
  });

  it('reports nothing when the work resolves', async () => {
    fireAndForget(Promise.resolve('done'), 'test-surface');
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(error).not.toHaveBeenCalled();
  });

  it('accepts a value that is not a promise', async () => {
    fireAndForget({ status: 'committed' }, 'test-surface');
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(error).not.toHaveBeenCalled();
  });

  it.each([
    ['a page leaving', () => new CacheNavigationError()],
    [
      'an enqueue a page leaving left uncertain',
      () => uncertainEnqueue(new CacheNavigationError()),
    ],
    [
      'a urql network error from a page leaving',
      () => new CombinedError({ networkError: new CacheNavigationError() }),
    ],
    [
      'a urql network error from an enqueue a page leaving left uncertain',
      () =>
        new CombinedError({
          networkError: uncertainEnqueue(new CacheNavigationError()),
        }),
    ],
  ])('reports nothing for %s', async (_, failure) => {
    fireAndForget(Promise.reject(failure()), 'test-surface');
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(error).not.toHaveBeenCalled();
  });

  it.each([
    ['a host disposed while it served', () => new CacheHostDisposedError()],
    [
      'an enqueue left uncertain for another reason',
      () => uncertainEnqueue(new Error('worker crashed')),
    ],
    [
      'a urql network error that is not navigation',
      () => new CombinedError({ networkError: new Error('Failed to fetch') }),
    ],
    [
      'a urql error with GraphQL errors beside navigation',
      () =>
        new CombinedError({
          networkError: new CacheNavigationError(),
          graphQLErrors: ['denied'],
        }),
    ],
  ])('reports %s', async (_, failure) => {
    const thrown = failure();
    fireAndForget(Promise.reject(thrown), 'test-surface');
    await vi.waitFor(() => {
      expect(error).toHaveBeenCalledWith(thrown, { surface: 'test-surface' });
    });
  });
});
