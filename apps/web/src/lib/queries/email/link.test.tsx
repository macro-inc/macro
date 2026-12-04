import type { Link as EmailLink } from '@service-email/generated/schemas';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { onlineManager } from '@tanstack/query-core';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { err, type Ok, ok } from 'neverthrow';
import { createSignal, Suspense } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { authKeys } from '../auth/keys';
import { emailKeys } from './keys';
import {
  invalidateEmailLinks,
  useDisableCalendarMutation,
  useEmailLinksQuery,
  useInboxHealthProbeQuery,
  usePrimaryEmailLinkId,
  useRemoveInboxMutation,
} from './link';
import { mountEmailMutation } from './tests/mutation';

const disableLinkCalendarMock = vi.hoisted(() => vi.fn());
const deleteLinkMock = vi.hoisted(() => vi.fn());
const getLinksMock = vi.hoisted(() => vi.fn());
const toastSuccessMock = vi.hoisted(() => vi.fn());
const healthCheckMock = vi.hoisted(() => vi.fn());
const [authenticated, setAuthenticated] = createSignal(true);
const invalidateCalendarViewsMock = vi.hoisted(() => vi.fn());

vi.mock('@service-email/client', () => ({
  emailClient: {
    deleteLink: deleteLinkMock,
    disableLinkCalendar: disableLinkCalendarMock,
    getLinks: getLinksMock,
    healthCheckLinks: healthCheckMock,
  },
}));

vi.mock('@queries/calendar/sync', () => ({
  invalidateCalendarViews: invalidateCalendarViewsMock,
}));

vi.mock('@queries/auth/user-info', () => ({ invalidateUserInfo: vi.fn() }));
vi.mock('./mail-accounts', () => ({ refreshMailAccounts: vi.fn() }));
vi.mock('@queries/soup/graphql/mail-list-revalidation', () => ({
  revalidateMailFolderLists: vi.fn(),
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { success: toastSuccessMock },
}));
vi.mock('@queries/soup/normalized-cache', () => ({
  invalidateAllSoup: vi.fn(),
}));
vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'macro|self',
  useIsAuthenticated: () => authenticated,
}));

let testQueryClient: QueryClient;

vi.mock('../client', () => ({
  get queryClient() {
    return testQueryClient;
  },
}));

const link = (id: string): EmailLink =>
  ({
    id,
    macro_id: 'macro|self',
    email_address: `${id}@example.com`,
    needs_calendar_permission: false,
    calendar_disabled: false,
    has_calendar_data: true,
  }) as unknown as EmailLink;

const cachedLinks = () =>
  testQueryClient.getQueryData<{ links: EmailLink[] }>(
    emailKeys.links('macro|self').queryKey
  )?.links ?? [];

const cachedLink = (id: string) => cachedLinks().find((it) => it.id === id);

afterEach(() => {
  cleanup();
  onlineManager.setOnline(true);
});

it('does not suspend an offline composer when its primary-inbox lookup resumes', async () => {
  testQueryClient.removeQueries({
    queryKey: emailKeys.links('macro|self').queryKey,
  });
  onlineManager.setOnline(false);
  const { promise, resolve } =
    Promise.withResolvers<Ok<{ links: EmailLink[] }, unknown>>();
  getLinksMock.mockReturnValue(promise);
  const Composer = () => {
    const primary = usePrimaryEmailLinkId();
    return <input aria-label="Composer" data-inbox={primary()} />;
  };
  render(() => (
    <QueryClientProvider client={testQueryClient}>
      <Suspense fallback={<div>Hidden composer</div>}>
        <Composer />
      </Suspense>
    </QueryClientProvider>
  ));
  const editor = screen.getByRole('textbox');
  onlineManager.setOnline(true);
  await vi.waitFor(() => expect(getLinksMock).toHaveBeenCalledOnce());
  expect(screen.queryByRole('textbox')).toBe(editor);
  resolve(ok({ links: [{ ...link('primary'), is_primary: true }] }));
  await vi.waitFor(() =>
    expect(editor.getAttribute('data-inbox')).toBe('primary')
  );
  expect(screen.getByRole('textbox')).toBe(editor);
});

beforeEach(() => {
  setAuthenticated(true);
  vi.clearAllMocks();
  testQueryClient = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  testQueryClient.setQueryData(authKeys.userInfo.queryKey, {
    id: 'macro|self',
    authenticated: true,
  });
  testQueryClient.setQueryData(emailKeys.links('macro|self').queryKey, {
    links: [link('inbox-a'), link('inbox-b')],
  });
});

it('starts account lookups and health probes only after sign-in and stops on logout', async () => {
  testQueryClient.clear();
  setAuthenticated(false);
  getLinksMock.mockResolvedValue(ok({ links: [] }));
  healthCheckMock.mockResolvedValue(ok({}));
  function Account() {
    const links = useEmailLinksQuery();
    const health = useInboxHealthProbeQuery();
    return (
      <>
        <button
          onClick={() => {
            testQueryClient.setQueryData(authKeys.userInfo.queryKey, {
              id: 'macro|self',
              authenticated: true,
            });
            setAuthenticated(true);
          }}
        >
          Sign in
        </button>
        <button onClick={() => setAuthenticated(false)}>Sign out</button>
        <span>
          {authenticated() && links.isSuccess && health.isSuccess
            ? 'Connected'
            : 'Anonymous'}
        </span>
      </>
    );
  }
  render(() => (
    <QueryClientProvider client={testQueryClient}>
      <Account />
    </QueryClientProvider>
  ));
  expect(screen.getByText('Anonymous')).toBeTruthy();
  expect(getLinksMock).not.toHaveBeenCalled();
  expect(healthCheckMock).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
  expect(await screen.findByText('Connected')).toBeTruthy();
  expect(getLinksMock).toHaveBeenCalledOnce();
  expect(healthCheckMock).toHaveBeenCalledOnce();
  fireEvent.click(screen.getByRole('button', { name: 'Sign out' }));
  await testQueryClient.invalidateQueries();
  expect(screen.getByText('Anonymous')).toBeTruthy();
  expect(getLinksMock).toHaveBeenCalledOnce();
  expect(healthCheckMock).toHaveBeenCalledOnce();
});

describe('useDisableCalendarMutation', () => {
  it('does not offer re-enable while the server is still deleting calendar data', async () => {
    let finish!: (value: Ok<Record<string, never>, never>) => void;
    disableLinkCalendarMock.mockReturnValue(
      new Promise((resolve) => {
        finish = resolve;
      })
    );
    const disable = mountEmailMutation(
      useDisableCalendarMutation,
      testQueryClient
    );
    const pending = disable.mutateAsync('inbox-a');
    await vi.waitFor(() =>
      expect(disableLinkCalendarMock).toHaveBeenCalledOnce()
    );
    expect(disable.isPending).toBe(true);
    expect(cachedLink('inbox-a')).toMatchObject({
      calendar_disabled: false,
      needs_calendar_permission: false,
      has_calendar_data: true,
    });
    finish(ok({}));
    await pending;
    expect(cachedLink('inbox-a')).toMatchObject({
      calendar_disabled: true,
      needs_calendar_permission: true,
      has_calendar_data: false,
    });
  });

  it('marks only the target inbox as deliberately calendar-less', async () => {
    disableLinkCalendarMock.mockResolvedValue(ok({}));
    const disable = mountEmailMutation(
      useDisableCalendarMutation,
      testQueryClient
    );

    await disable.mutateAsync('inbox-a');

    expect(cachedLink('inbox-a')).toMatchObject({
      calendar_disabled: true,
      needs_calendar_permission: true,
      has_calendar_data: false,
    });
    expect(cachedLink('inbox-b')).toMatchObject({
      calendar_disabled: false,
      needs_calendar_permission: false,
      has_calendar_data: true,
    });
    expect(disableLinkCalendarMock).toHaveBeenCalledWith({
      linkId: 'inbox-a',
    });
    expect(invalidateCalendarViewsMock).toHaveBeenCalledTimes(1);
  });

  it('keeps the previous links when the request fails', async () => {
    disableLinkCalendarMock.mockResolvedValue(
      err([{ code: 'HTTP_ERROR' as const, message: 'nope' }])
    );
    const disable = mountEmailMutation(
      useDisableCalendarMutation,
      testQueryClient
    );

    await expect(disable.mutateAsync('inbox-a')).rejects.toThrow();

    expect(cachedLink('inbox-a')).toMatchObject({
      calendar_disabled: false,
      needs_calendar_permission: false,
      has_calendar_data: true,
    });
    expect(invalidateCalendarViewsMock).not.toHaveBeenCalled();
  });
});

describe('removing an inbox', () => {
  const shared: EmailLink = {
    ...link('shared'),
    macro_id: 'macro|owner',
  } as EmailLink;

  function Lists() {
    const usable = useEmailLinksQuery(() => true);
    const all = useEmailLinksQuery(() => true, { includeRemoving: true });
    return (
      <>
        <ul aria-label="Usable">
          {usable.data?.links.map((it) => (
            <li>{it.id}</li>
          ))}
        </ul>
        <ul aria-label="Settings">
          {all.data?.links.map((it) => (
            <li>{`${it.id}${it.removing ? ' removing' : ''}`}</li>
          ))}
        </ul>
      </>
    );
  }

  const listed = (name: string) =>
    Array.from(
      screen.getByRole('list', { name }).querySelectorAll('li'),
      (item) => item.textContent
    );

  it('keeps the viewer’s own inbox listed as removing until its deletion finishes', async () => {
    const remove = mountEmailMutation(useRemoveInboxMutation, testQueryClient);
    const deleted = Promise.withResolvers<Ok<void, never>>();
    deleteLinkMock.mockReturnValue(deleted.promise);
    const removing = remove.mutateAsync('inbox-a');

    await vi.waitFor(() => expect(deleteLinkMock).toHaveBeenCalledOnce());
    expect(cachedLink('inbox-a')).toMatchObject({ removing: true });
    expect(cachedLink('inbox-b')?.removing).toBeUndefined();

    getLinksMock.mockResolvedValue(
      ok({ links: [{ ...link('inbox-a'), removing: true }, link('inbox-b')] })
    );
    deleted.resolve(ok(undefined));
    await removing;
    expect(cachedLink('inbox-a')).toMatchObject({ removing: true });
    expect(toastSuccessMock).not.toHaveBeenCalled();
  });

  it('drops an inbox shared with the viewer at once', async () => {
    testQueryClient.setQueryData(emailKeys.links('macro|self').queryKey, {
      links: [link('inbox-a'), shared],
    });
    getLinksMock.mockResolvedValue(ok({ links: [link('inbox-a')] }));
    deleteLinkMock.mockResolvedValue(ok(undefined));
    const remove = mountEmailMutation(useRemoveInboxMutation, testQueryClient);

    await remove.mutateAsync('shared');

    expect(cachedLink('shared')).toBeUndefined();
    expect(toastSuccessMock).not.toHaveBeenCalled();
  });

  it('lists a removing inbox only where its removal is shown, and announces it once it is gone', async () => {
    const removingLinks = {
      links: [{ ...link('inbox-a'), removing: true }, link('inbox-b')],
    };
    testQueryClient.setQueryData(
      emailKeys.links('macro|self').queryKey,
      removingLinks
    );
    getLinksMock.mockResolvedValue(ok(removingLinks));
    render(() => (
      <QueryClientProvider client={testQueryClient}>
        <Lists />
      </QueryClientProvider>
    ));

    await vi.waitFor(() =>
      expect(listed('Settings')).toEqual(['inbox-a removing', 'inbox-b'])
    );
    expect(listed('Usable')).toEqual(['inbox-b']);

    getLinksMock.mockResolvedValue(ok({ links: [link('inbox-b')] }));
    invalidateEmailLinks();

    await vi.waitFor(() => expect(listed('Settings')).toEqual(['inbox-b']));
    expect(toastSuccessMock).toHaveBeenCalledOnce();
    expect(toastSuccessMock).toHaveBeenCalledWith(
      'inbox-a@example.com removed'
    );

    const reads = getLinksMock.mock.calls.length;
    invalidateEmailLinks();
    await vi.waitFor(() =>
      expect(getLinksMock).toHaveBeenCalledTimes(reads + 1)
    );
    expect(toastSuccessMock).toHaveBeenCalledOnce();
  });

  it('does not announce an inbox that leaves the list without being removed', async () => {
    getLinksMock.mockResolvedValue(ok({ links: [link('inbox-b')] }));
    render(() => (
      <QueryClientProvider client={testQueryClient}>
        <Lists />
      </QueryClientProvider>
    ));
    invalidateEmailLinks();

    await vi.waitFor(() => expect(listed('Settings')).toEqual(['inbox-b']));
    expect(toastSuccessMock).not.toHaveBeenCalled();
  });
});
