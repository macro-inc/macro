import { t } from '@app/lib/i18n';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { ok } from 'neverthrow';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type {
  EmailPolicyOutcome,
  EmailPolicySource,
  EmailPolicyView,
} from '../context/email-policy';
import { createEmailPolicySettings } from '../primitives/email-policy-settings';
import { type EmailPolicyPage, EmailPolicyPages } from './email-policy-pages';

const RULES = {
  schema_version: 1,
  include: [{ kind: 'domain' as const, domain: 'example.com' }],
};

const OUTCOME: EmailPolicyOutcome = {
  audit_event_id: 'event-1',
  effect: '',
  enabled: true,
  mode: 'all',
  replayed: false,
  revision: null,
  token: { kind: 'legacy', fingerprint: 'next' },
};

function renderModePage(
  initial: EmailPolicyView,
  page: EmailPolicyPage = 'mode'
) {
  const [view, setView] = createSignal(initial);
  const go = vi.fn();
  const stop = vi.fn();
  const change = vi
    .fn<EmailPolicySource['change']>()
    .mockResolvedValue(ok(OUTCOME));
  const source: EmailPolicySource = {
    scope: () => 'account-session-team',
    createRuleName: () => () => undefined,
    createPreview: () => ({
      data: undefined,
      isPending: true,
      isSuccess: false,
      isError: false,
      isLoading: false,
      refetch: async () => undefined,
    }),
    createCorrespondents: () => ({
      data: undefined,
      isPending: true,
      isSuccess: false,
      isError: false,
      isLoading: false,
      refetch: async () => undefined,
    }),
    createCorrespondentSearch: () => () => [],
    query: {
      get data() {
        return view();
      },
      isPending: false,
      isSuccess: true,
      isError: false,
      isLoading: false,
      refetch: async () => undefined,
    },
    read: vi
      .fn<EmailPolicySource['read']>()
      .mockImplementation(async () => ok(view())),
    validate: vi.fn<EmailPolicySource['validate']>(),
    change,
    preview: vi.fn<EmailPolicySource['preview']>().mockResolvedValue(ok(null)),
    startPreview: vi.fn<EmailPolicySource['startPreview']>(),
    rewrite: vi.fn<EmailPolicySource['rewrite']>(),
    cancelPreview: vi
      .fn<EmailPolicySource['cancelPreview']>()
      .mockResolvedValue(ok(undefined)),
    history: vi
      .fn<EmailPolicySource['history']>()
      .mockResolvedValue(ok({ events: [] })),
    revision: vi
      .fn<EmailPolicySource['revision']>()
      .mockResolvedValue(ok(null)),
  };

  let settings!: ReturnType<typeof createEmailPolicySettings>;
  render(() => {
    settings = createEmailPolicySettings(source, () => true);
    return (
      <EmailPolicyPages settings={settings} page={page} go={go} stop={stop} />
    );
  });

  return { go, stop, change, setView, settings };
}

afterEach(cleanup);

describe('EmailPolicyPages mode selection', () => {
  it('marks All eligible email as Current and drops Review and opt in while sharing all mail', () => {
    const { go, stop } = renderModePage({
      authoring_available: true,
      enabled: true,
      mode: 'all',
      effect: '',
      link_id: 'link-1',
      mailbox_email: 'owner@example.com',
      token: { kind: 'legacy', fingerprint: 'first' },
    });

    expect(screen.getAllByText('Current')).toHaveLength(1);
    expect(
      screen.queryByRole('button', { name: 'Review and opt in' })
    ).toBeNull();
    expect(screen.getByRole('button', { name: 'Set up rules' })).toBeTruthy();
    expect(
      screen.getByRole('button', { name: 'Stop sharing my emails' })
    ).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Set up rules' }));
    expect(go).toHaveBeenCalledWith('editor');

    fireEvent.click(
      screen.getByRole('button', { name: 'Stop sharing my emails' })
    );
    expect(stop).toHaveBeenCalledOnce();
  });

  it('marks Selected by rules as Current and offers Review and opt in and Stop', () => {
    const { go } = renderModePage({
      authoring_available: true,
      enabled: true,
      mode: 'selected',
      effect: '',
      link_id: 'link-1',
      mailbox_email: 'owner@example.com',
      rules: RULES,
      revision: 1,
      token: { kind: 'legacy', fingerprint: 'first' },
    });

    expect(screen.getAllByText('Current')).toHaveLength(1);
    expect(screen.queryByRole('button', { name: 'Set up rules' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Edit JSON' })).toBeNull();
    expect(
      screen.getByRole('button', { name: 'Review and opt in' })
    ).toBeTruthy();
    expect(
      screen.getByRole('button', { name: 'Stop sharing my emails' })
    ).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Review and opt in' }));
    expect(go).toHaveBeenCalledWith('all');
  });

  it('marks Sharing off as Current and drops Stop sharing my emails when off', () => {
    const { go } = renderModePage({
      authoring_available: true,
      enabled: false,
      mode: 'all',
      effect: '',
      link_id: 'link-1',
      mailbox_email: 'owner@example.com',
      token: { kind: 'legacy', fingerprint: 'first' },
    });

    expect(screen.getAllByText('Current')).toHaveLength(1);
    expect(
      screen.queryByRole('button', { name: 'Stop sharing my emails' })
    ).toBeNull();
    expect(screen.getByRole('button', { name: 'Set up rules' })).toBeTruthy();
    expect(
      screen.getByRole('button', { name: 'Review and opt in' })
    ).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Review and opt in' }));
    expect(go).toHaveBeenCalledWith('all');
  });

  it('disables the opt-in confirmation when already sharing all eligible email', () => {
    const { change } = renderModePage(
      {
        authoring_available: true,
        enabled: true,
        mode: 'all',
        effect: '',
        link_id: 'link-1',
        mailbox_email: 'owner@example.com',
        token: { kind: 'legacy', fingerprint: 'first' },
      },
      'all'
    );

    const button = screen.getByRole('button', {
      name: 'Share all eligible email',
    });
    expect(button).toHaveProperty('disabled', true);
    fireEvent.click(button);
    expect(change).not.toHaveBeenCalled();
  });

  it('keeps the active mode marked Current and shows Stopping… while stopping is in flight', () => {
    const { settings, setView } = renderModePage({
      authoring_available: true,
      enabled: true,
      mode: 'all',
      effect: '',
      link_id: 'link-1',
      mailbox_email: 'owner@example.com',
      token: { kind: 'legacy', fingerprint: 'first' },
    });

    expect(settings.beginStop()).toBe(true);
    setView({
      authoring_available: true,
      enabled: false,
      mode: 'all',
      effect: '',
      link_id: 'link-1',
      mailbox_email: 'owner@example.com',
      token: { kind: 'legacy', fingerprint: 'next' },
    });

    const stoppingButton = screen.getByRole('button', { name: 'Stopping…' });
    expect(stoppingButton).toHaveProperty('disabled', true);
    expect(screen.getAllByText('Current')).toHaveLength(1);
    expect(
      screen.queryByRole('button', { name: 'Review and opt in' })
    ).toBeNull();

    settings.endStop(false);
    setView({
      authoring_available: true,
      enabled: true,
      mode: 'all',
      effect: '',
      link_id: 'link-1',
      mailbox_email: 'owner@example.com',
      token: { kind: 'legacy', fingerprint: 'first' },
    });
    const retryButton = screen.getByRole('button', {
      name: 'Stop sharing my emails',
    });
    expect(retryButton).toHaveProperty('disabled', false);
  });
});

describe('EmailPolicyPages editor', () => {
  const SELECTED: EmailPolicyView = {
    authoring_available: true,
    enabled: true,
    mode: 'selected',
    effect: '',
    link_id: 'link-1',
    mailbox_email: 'owner@example.com',
    rules: RULES,
    revision: 1,
    token: { kind: 'legacy', fingerprint: 'first' },
  };
  const UNSAVED = '{"schema_version":1,"include":[]}';

  function editRules() {
    const rendered = renderModePage(SELECTED, 'editor');
    rendered.settings.beginEdit();
    fireEvent.input(
      screen.getByRole('textbox', { name: 'Sharing rules JSON' }),
      { target: { value: UNSAVED } }
    );
    expect(rendered.settings.state.draft).toBe(UNSAVED);
    return rendered;
  }

  for (const exit of ['Cancel', 'CRM']) {
    it(`drops the unsaved draft when leaving by ${exit}, so reopening starts from the saved rules`, () => {
      const { go, settings } = editRules();
      fireEvent.click(screen.getByRole('button', { name: exit }));
      expect(go).toHaveBeenCalledWith('overview');
      settings.beginEdit();
      expect(settings.state.draft).toBe(JSON.stringify(RULES, null, 2));
    });
  }

  it('keeps the unsaved draft across Preview counts and Rule format', () => {
    const { go, settings } = editRules();
    fireEvent.click(screen.getByRole('button', { name: 'Preview counts' }));
    expect(go).toHaveBeenCalledWith('preview');
    fireEvent.click(screen.getByRole('button', { name: 'Rule format' }));
    expect(go).toHaveBeenCalledWith('format');
    settings.beginEdit();
    expect(settings.state.draft).toBe(UNSAVED);
  });
});

describe('EmailPolicyPages after sharing stops', () => {
  const stopped = (owner_kind: 'member' | 'shared') =>
    renderModePage(
      {
        authoring_available: true,
        enabled: false,
        mode: 'selected',
        owner_kind,
        effect: '',
        link_id: 'link-1',
        mailbox_email: 'inbox@example.com',
        token: { kind: 'legacy', fingerprint: 'first' },
      },
      'stopped'
    );

  it('speaks of the shared inbox, not the reader’s own mailbox', () => {
    stopped('shared');

    expect(
      screen.getByText(
        t('crm.policyStoppedMailboxDescription', {
          mailbox: 'inbox@example.com',
        })
      )
    ).toBeTruthy();
    expect(screen.getByText(t('crm.policyOffMailbox'))).toBeTruthy();
    expect(screen.getByText(t('crm.policyStoppedSharedSection'))).toBeTruthy();
    expect(screen.getByText(t('crm.policyRecordsRemainShared'))).toBeTruthy();
    expect(screen.getByText(t('crm.policySharedInboxConnected'))).toBeTruthy();
    expect(screen.queryByText(t('crm.privacyContributionTitle'))).toBeNull();
    expect(screen.queryByText(t('crm.policyRecordsRemain'))).toBeNull();
    expect(screen.queryByText(t('crm.policyInboxConnected'))).toBeNull();
    expect(screen.queryByText(t('crm.policyStoppedDescription'))).toBeNull();
  });

  it('keeps speaking of the reader’s own mailbox', () => {
    stopped('member');

    expect(screen.getByText(t('crm.policyStoppedDescription'))).toBeTruthy();
    expect(screen.getByText(t('crm.privacyContributionTitle'))).toBeTruthy();
    expect(screen.getByText(t('crm.policyInboxConnected'))).toBeTruthy();
    expect(screen.queryByText(t('crm.policySharedInboxConnected'))).toBeNull();
  });
});
