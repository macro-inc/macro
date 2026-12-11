import { ok } from 'neverthrow';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  choose: vi.fn(),
  openImap: vi.fn(),
  start: vi.fn(),
  startOutlook: vi.fn(),
  authenticate: vi.fn(),
  provision: vi.fn(),
  refetch: vi.fn(),
  success: vi.fn(),
  failure: vi.fn(),
  alert: vi.fn(),
  links: [] as { id: string; email_address: string; provider: string }[],
  linksLoaded: true,
  desktop: false,
  mobile: true,
  openDesktop: vi.fn(),
  paywall: vi.fn(),
}));

vi.mock('@app/constants/routerBase', () => ({
  ROUTER_BASE_CONCAT: '/app/',
  toBaseRelative: (value: string) => value.replace(/^\/app/, ''),
}));
vi.mock('@core/auth', () => ({ updateUserAuth: vi.fn() }));
vi.mock('@core/auth/native-auth', () => ({
  openDesktopAuthSession: mocks.openDesktop,
  createNativeAuthSession: () => ({
    callbackUrl: 'macro://android-auth/test-attempt',
    authenticate: mocks.authenticate,
  }),
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { success: mocks.success, failure: mocks.failure, alert: mocks.alert },
}));
vi.mock('@core/constant/PaywallState', () => ({
  PaywallKey: { MULTI_INBOX: 'multi-inbox' },
  usePaywallState: () => ({ showPaywall: mocks.paywall }),
}));
vi.mock('@core/mobile/isNativeMobilePlatform', () => ({
  isNativeMobilePlatform: () => mocks.mobile,
}));
vi.mock('@core/util/platform', () => ({
  isPlatform: () => mocks.desktop,
  isTauri: () => mocks.mobile || mocks.desktop,
}));
vi.mock('@core/util/webOrigin', () => ({
  getWebOrigin: () => 'https://dev.macro.com',
}));
vi.mock('@queries/auth', () => ({
  useInitGmailLink: () => ({ mutateAsync: mocks.start }),
}));
vi.mock('@queries/auth/account-scope', () => ({
  currentQueryAccount: () => ({ userId: 'test-user', session: 1 }),
  isCurrentQueryAccount: () => true,
}));
vi.mock('@queries/auth/outlook-link', () => ({
  useInitOutlookLink: () => ({ mutateAsync: mocks.startOutlook }),
  prefetchEmailConnectionProviders: vi.fn(),
}));
vi.mock('@queries/auth/user-info', () => ({ invalidateUserInfo: vi.fn() }));
vi.mock('@queries/email/link', () => ({
  invalidateEmailLinks: vi.fn(),
  useEmailLinksQuery: () => ({
    refetch: mocks.refetch,
    isPending: !mocks.linksLoaded,
    data: mocks.linksLoaded ? { links: mocks.links } : undefined,
  }),
}));
vi.mock('@service-email/client', () => ({
  emailClient: { init: mocks.provision },
  ALREADY_INITIALIZED_CODE: 'ALREADY_INITIALIZED',
  INBOX_BEING_REMOVED_CODE: 'INBOX_BEING_REMOVED',
  INBOX_CHANGED_CODE: 'INBOX_CHANGED',
  INBOX_IDENTITY_CONFLICT_CODE: 'INBOX_IDENTITY_CONFLICT',
  NO_GMAIL_GRANT_CODE: 'NO_GMAIL_GRANT',
  SHARED_INBOX_CONFLICT_CODE: 'SHARED_INBOX_CONFLICT',
}));
vi.mock('./share-conflict', () => ({ requestShareInboxConfirmation: vi.fn() }));

vi.mock('./ProviderDialog', () => ({ selectEmailProvider: mocks.choose }));
vi.mock('./ImapConnectDialog', () => ({ openImapConnection: mocks.openImap }));
vi.mock('./sender-name', () => ({ profileSenderName: () => 'Test Person' }));

import { useAddInboxFlow } from './index';
import { consumeInboxLinkReturn } from './return-layout';

beforeEach(() => {
  vi.clearAllMocks();
  vi.useFakeTimers();
  mocks.desktop = false;
  mocks.mobile = true;
  mocks.openDesktop.mockResolvedValue({ success: true });
  sessionStorage.clear();
  vi.stubGlobal('window', {
    location: {
      origin: 'http://tauri.localhost',
      pathname: '/app/home/~/settings/connections',
      search: '?view=all',
      hash: '#selection',
      href: 'http://tauri.localhost/app/home/~/settings/connections?view=all#selection',
    },
  });
  mocks.start.mockResolvedValue(
    ok({
      link_id: 'pending-link',
      authorization_url: 'https://accounts.google.com/authorize',
    })
  );
  mocks.authenticate.mockResolvedValue({ success: true });
  mocks.provision.mockResolvedValue(ok({ link_id: 'new-inbox' }));
  mocks.refetch.mockImplementation(async () => ({
    data: { links: mocks.links },
  }));
  mocks.links = [];
  mocks.linksLoaded = true;
});

afterEach(() => {
  vi.runOnlyPendingTimers();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('IMAP setup that suggests OAuth', () => {
  beforeEach(() => {
    mocks.mobile = false;
    mocks.desktop = true;
  });

  it('uses the address returned by IMAP setup for the OAuth login hint', async () => {
    mocks.openImap.mockResolvedValueOnce({
      type: 'oauth',
      provider: 'GMAIL',
      emailAddress: 'entered@example.com',
    });

    await useAddInboxFlow()({
      provider: 'IMAP',
      emailAddress: 'initial@example.com',
    });

    expect(mocks.openDesktop).toHaveBeenCalledExactlyOnceWith(
      'https://accounts.google.com/authorize?login_hint=entered%40example.com'
    );
  });

  it('retains duplicate-inbox detection when IMAP suggests a provider', async () => {
    mocks.links = [
      {
        id: 'pending-link',
        email_address: 'entered@example.com',
        provider: 'GMAIL',
      },
    ];
    mocks.openImap.mockResolvedValueOnce({
      type: 'oauth',
      provider: 'GMAIL',
      emailAddress: 'entered@example.com',
    });

    await useAddInboxFlow()({ provider: 'IMAP' });

    expect(consumeInboxLinkReturn('pending-link')?.addition).toEqual({
      provider: 'GMAIL',
      connectedInboxes: [
        { id: 'pending-link', emailAddress: 'entered@example.com' },
      ],
    });
    expect(mocks.openDesktop).toHaveBeenCalledExactlyOnceWith(
      'https://accounts.google.com/authorize?login_hint=entered%40example.com'
    );
  });

  it('forwards prefilled address and autoDiscover to the IMAP connect dialog', async () => {
    mocks.openImap.mockResolvedValueOnce(undefined);

    await useAddInboxFlow()({
      provider: 'IMAP',
      emailAddress: 'verified@example.org',
      autoDiscover: true,
    });

    expect(mocks.openImap).toHaveBeenCalledExactlyOnceWith(
      null,
      'verified@example.org',
      undefined,
      'Test Person',
      true
    );
  });
});
