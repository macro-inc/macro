/**
 * @vitest-environment jsdom
 */

import {
  MODEL_PRETTYNAME,
  RETIRED_MODELS,
} from '@core/component/AI/constant/model';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { EmailSettings } from './email-settings';

const mocks = vi.hoisted(() => ({
  query: {} as Record<string, unknown>,
  paid: true,
  draftSettings: {} as Record<string, unknown>,
  saveDraftSettings: vi.fn(),
}));

vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: true }),
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { success: vi.fn(), failure: vi.fn() },
}));
vi.mock('@core/constant/SettingsState', () => ({
  useSettingsState: () => ({ openSettings: vi.fn() }),
}));
vi.mock('@core/constant/settingsTabsConfig', () => ({
  useSettingsTabAvailable: () => () => false,
}));
vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'macro|owner@example.com',
}));
vi.mock('@core/email-link', () => ({
  useEmailLinks: () => ({ query: mocks.query }),
}));
vi.mock('@queries/email/settings', () => ({
  useUpdateEmailSettingsMutation: () => ({ isPending: false, mutate: vi.fn() }),
}));
vi.mock('@core/auth/license', () => ({
  useHasPaidAccess: () => () => mocks.paid,
}));
vi.mock('@queries/email/draft-reply', () => ({
  useDraftReplySettingsQuery: () => mocks.draftSettings,
  useSaveDraftReplySettingsMutation: () => ({
    mutate: mocks.saveDraftSettings,
  }),
}));
vi.mock('./Email', () => ({ EmailCard: () => null }));
vi.mock('./SignatureSection', () => ({
  SignatureSection: (props: {
    link: { email_address: string };
    shared?: boolean;
  }) => {
    const row = document.createElement('p');
    row.textContent = `Signature for ${props.link.email_address}${props.shared ? ', shared' : ''}`;
    return row;
  },
}));

const link = {
  id: 'link-1',
  macro_id: 'macro|owner@example.com',
  email_address: 'owner@example.com',
  settings: { read_receipts_enabled: true },
};

afterEach(() => {
  cleanup();
});

describe('EmailSettings read receipts', () => {
  it('keeps cached account switches when a refetch fails', () => {
    mocks.query = {
      isPending: false,
      isError: true,
      isSuccess: false,
      data: { links: [link] },
      refetch: vi.fn(),
    };
    render(() => <EmailSettings displayOptions={false} />);

    expect(
      screen.getByRole('switch', {
        name: 'Read receipts for owner@example.com',
      })
    ).toBeTruthy();
    expect(screen.queryByText("Couldn't load accounts")).toBeNull();
  });

  it('offers a retry only when no accounts have loaded', () => {
    mocks.query = {
      isPending: false,
      isError: true,
      isSuccess: false,
      data: undefined,
      refetch: vi.fn(),
    };
    render(() => <EmailSettings displayOptions={false} />);

    expect(screen.getByText("Couldn't load accounts")).toBeTruthy();
    expect(
      screen.queryByRole('switch', { name: /^Read receipts for / })
    ).toBeNull();
  });
});

describe('EmailSignatures', () => {
  it('lists shared inboxes beside owned ones and marks them shared', () => {
    mocks.query = {
      isPending: false,
      isError: false,
      isSuccess: true,
      data: {
        links: [
          link,
          {
            id: 'link-2',
            macro_id: 'macro|helpdesk@example.com',
            email_address: 'helpdesk@example.com',
            settings: { read_receipts_enabled: true },
          },
        ],
      },
      refetch: vi.fn(),
    };
    render(() => <EmailSettings displayOptions={false} />);

    expect(screen.getByText('Signature for owner@example.com')).toBeTruthy();
    expect(
      screen.getByText('Signature for helpdesk@example.com, shared')
    ).toBeTruthy();
  });
});

describe('Draft reply settings', () => {
  const loaded = (settings: Record<string, unknown>) => {
    mocks.query = {
      isPending: false,
      isError: false,
      isSuccess: true,
      data: { links: [link] },
      refetch: vi.fn(),
    };
    mocks.draftSettings = {
      isPending: false,
      data: {
        click_model: null,
        ahead_enabled: false,
        ahead_model: null,
        ...settings,
      },
    };
  };

  it('offers a model for clicks, and one for drafts ahead of time while they are on', () => {
    mocks.paid = true;
    loaded({});
    render(() => <EmailSettings displayOptions={false} />);

    expect(
      screen.getByRole('button', { name: /^Draft reply model/ }).textContent
    ).toContain('Free model');
    expect(
      screen.queryByRole('button', { name: /^Ahead-of-time draft model/ })
    ).toBeNull();

    fireEvent.click(
      screen.getByRole('switch', {
        name: 'Draft replies to Focus emails ahead of time',
      })
    );
    expect(mocks.saveDraftSettings).toHaveBeenCalledWith(
      { click_model: null, ahead_enabled: true, ahead_model: null },
      expect.anything()
    );
  });

  it('shows a retired choice as the model that now writes its drafts', () => {
    mocks.paid = true;
    const retired = Object.keys(RETIRED_MODELS)[0];
    loaded({ click_model: retired });
    render(() => <EmailSettings displayOptions={false} />);

    expect(
      screen.getByRole('button', { name: /^Draft reply model/ }).textContent
    ).toContain(MODEL_PRETTYNAME[RETIRED_MODELS[retired]]);
  });

  it('shows the ahead-of-time model while the switch is on', () => {
    mocks.paid = true;
    loaded({ ahead_enabled: true });
    render(() => <EmailSettings displayOptions={false} />);

    expect(
      screen.getByRole('button', { name: /^Ahead-of-time draft model/ })
    ).toBeTruthy();
  });

  it('leaves model choices out on the free plan', () => {
    mocks.paid = false;
    loaded({ ahead_enabled: true });
    render(() => <EmailSettings displayOptions={false} />);

    expect(
      screen.queryByRole('button', { name: /^Draft reply model/ })
    ).toBeNull();
    expect(
      screen.queryByRole('button', { name: /^Ahead-of-time draft model/ })
    ).toBeNull();
    expect(
      screen.getByRole('switch', {
        name: 'Draft replies to Focus emails ahead of time',
      })
    ).toBeTruthy();
  });
});
