import type { Link } from '@service-email/generated/schemas';
import { beforeEach, expect, it, vi } from 'vitest';
import {
  connectCalendarOptions,
  useConnectCalendar,
} from './use-connect-calendar';

const mocks = vi.hoisted(() => ({
  viewer: 'macro|viewer@example.com',
  start: vi.fn(),
  refetch: vi.fn(),
}));

vi.mock('@core/context/user', () => ({ useUserId: () => () => mocks.viewer }));
vi.mock('@core/email-link', () => ({ useAddInboxFlow: () => mocks.start }));
vi.mock('@queries/email/link', () => ({
  useEmailLinksQuery: () => ({
    isPending: true,
    data: undefined,
    refetch: mocks.refetch,
  }),
}));

const VIEWER = mocks.viewer;

beforeEach(() => {
  mocks.start.mockReset();
  mocks.refetch.mockReset();
});

function link(overrides: Partial<Link>): Link {
  return {
    id: 'link-1',
    macro_id: VIEWER,
    email_address: 'viewer@example.com',
    provider: 'GMAIL',
    is_primary: true,
    is_sync_active: true,
    needs_reauth: false,
    needs_calendar_permission: false,
    calendar_disabled: false,
    has_calendar_data: false,
    ...overrides,
  } as Link;
}

const optionsFor = (links: Link[]) => connectCalendarOptions(links, VIEWER);

it('grants calendar access to an inbox connected without it, as Grant access does', () => {
  expect(
    optionsFor([
      link({
        id: 'outlook-1',
        provider: 'OUTLOOK',
        email_address: 'work@example.com',
        needs_calendar_permission: true,
      }),
    ])
  ).toEqual({
    scopes: 'calendar',
    provider: 'OUTLOOK',
    reconnectLinkId: 'outlook-1',
    emailAddress: 'work@example.com',
  });
});

it('reconnects an inbox whose calendar stopped syncing, as Reconnect does', () => {
  expect(
    optionsFor([
      link({ needs_calendar_permission: true, has_calendar_data: true }),
    ])
  ).toEqual({
    scopes: 'calendar',
    provider: 'GMAIL',
    reconnectLinkId: 'link-1',
    emailAddress: 'viewer@example.com',
  });
});

it('asks an expired inbox for its mailbox and calendar together', () => {
  expect(optionsFor([link({ needs_reauth: true })])).toMatchObject({
    scopes: 'gmail_and_calendar',
    reconnectLinkId: 'link-1',
  });
});

it('fixes the primary inbox first', () => {
  expect(
    optionsFor([
      link({
        id: 'other',
        is_primary: false,
        email_address: 'other@example.com',
        needs_calendar_permission: true,
      }),
      link({ id: 'primary', needs_calendar_permission: true }),
    ])
  ).toMatchObject({ reconnectLinkId: 'primary' });
});

it('passes over a calendar the person turned off for an inbox that never had one', () => {
  expect(
    optionsFor([
      link({
        id: 'turned-off',
        needs_calendar_permission: true,
        calendar_disabled: true,
      }),
      link({
        id: 'never-granted',
        is_primary: false,
        provider: 'OUTLOOK',
        email_address: 'work@example.com',
        needs_calendar_permission: true,
      }),
    ])
  ).toMatchObject({ reconnectLinkId: 'never-granted', provider: 'OUTLOOK' });
});

it('turns a calendar the person turned off back on when it is the only one', () => {
  expect(
    optionsFor([
      link({ needs_calendar_permission: true, calendar_disabled: true }),
    ])
  ).toEqual({
    scopes: 'calendar',
    provider: 'GMAIL',
    reconnectLinkId: 'link-1',
    emailAddress: 'viewer@example.com',
  });
});

it("connects a new account when the person's inboxes all have calendar access", () => {
  expect(optionsFor([link({})])).toEqual({ scopes: 'gmail_and_calendar' });
});

it('connects a new account rather than one delegated by someone else', () => {
  expect(
    optionsFor([
      link({
        macro_id: 'macro|owner@example.com',
        needs_calendar_permission: true,
      }),
    ])
  ).toEqual({ scopes: 'gmail_and_calendar' });
});

it('connects a new account when the person has no inbox', () => {
  expect(optionsFor([])).toEqual({ scopes: 'gmail_and_calendar' });
});

it('waits for the inbox list before choosing what Connect calendar connects', async () => {
  mocks.refetch.mockResolvedValue({
    data: { links: [link({ needs_calendar_permission: true })] },
  });
  await useConnectCalendar()();
  expect(mocks.start).toHaveBeenCalledWith({
    scopes: 'calendar',
    provider: 'GMAIL',
    reconnectLinkId: 'link-1',
    emailAddress: 'viewer@example.com',
    purpose: 'calendar',
  });
});

it("connects another account when the inbox list can't be read", async () => {
  mocks.refetch.mockResolvedValue({ data: undefined });
  await useConnectCalendar()();
  expect(mocks.start).toHaveBeenCalledWith({
    scopes: 'gmail_and_calendar',
    purpose: 'calendar',
  });
});
