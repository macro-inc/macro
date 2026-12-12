import { t } from '@app/lib/i18n';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { err, ok } from 'neverthrow';
import { createComputed, createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type {
  EmailPolicyOutcome,
  EmailPolicySource,
  EmailPolicyView,
  EmailRuleValidation,
} from '../context/email-policy';
import type { KeptValue } from '../context/settings-place';
import { emailSharingMode } from '../core/email-policy';
import { partitionBlockedDomains } from '../core/email-privacy';
import {
  createEmailPolicySettings,
  type KeptPolicyEdit,
} from './email-policy-settings';

const RULES = {
  schema_version: 1,
  include: [{ kind: 'domain' as const, domain: 'example.com' }],
};
const INITIAL: EmailPolicyView = {
  authoring_available: true,
  enabled: true,
  mode: 'selected',
  effect: '',
  rules: RULES,
  revision: 1,
  token: { kind: 'legacy', fingerprint: 'first' },
};
const SAVED: EmailPolicyOutcome = {
  audit_event_id: 'event',
  effect: '',
  enabled: true,
  mode: 'selected',
  replayed: false,
  revision: 2,
  token: { kind: 'legacy', fingerprint: 'second' },
};
const cleanups: (() => void)[] = [];
afterEach(() => {
  for (const dispose of cleanups.splice(0)) dispose();
});

function mount(
  gate = true,
  options: { kept?: KeptValue<KeptPolicyEdit>; scope?: string } = {}
) {
  return createRoot((dispose) => {
    cleanups.push(dispose);
    const [view, setView] = createSignal(INITIAL);
    const [enabled, setEnabled] = createSignal(gate);
    const [scope, setScope] = createSignal(
      options.scope ?? 'account-session-team'
    );
    const validate = vi.fn<EmailPolicySource['validate']>().mockResolvedValue(
      ok({
        rules: RULES,
        effect: '',
        inactive_rule_indices: [],
        broad_rule_indices: [],
      })
    );
    const change = vi
      .fn<EmailPolicySource['change']>()
      .mockResolvedValue(ok(SAVED));
    const rewrite = vi.fn<EmailPolicySource['rewrite']>();
    const source: EmailPolicySource = {
      scope,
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
      validate,
      change,
      preview: vi
        .fn<EmailPolicySource['preview']>()
        .mockResolvedValue(ok(null)),
      startPreview: vi.fn<EmailPolicySource['startPreview']>(),
      rewrite,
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
    return {
      settings: createEmailPolicySettings(
        source,
        enabled,
        undefined,
        options.kept
      ),
      source,
      validate,
      change,
      rewrite,
      setEnabled,
      setView,
      setScope,
      dispose,
    };
  });
}

describe('email sharing decisions', () => {
  it('does not mutate when settings or the editor open', () => {
    const { settings, validate, change } = mount();
    settings.beginEdit();
    expect(settings.state.draft).toBe(JSON.stringify(RULES, null, 2));
    expect(validate).not.toHaveBeenCalled();
    expect(change).not.toHaveBeenCalled();
  });

  it('validates before saving and submits only the canonical rules', async () => {
    const { settings, validate, change } = mount();
    const order: string[] = [];
    const canonical: EmailRuleValidation = {
      rules: RULES,
      effect: '',
      broad_rule_indices: [0],
      inactive_rule_indices: [],
    };
    validate.mockImplementation(async () => {
      order.push('validate');
      return ok(canonical);
    });
    change.mockImplementation(async (command) => {
      order.push('save');
      expect(command.change).toEqual({ action: 'replace_rules', rules: RULES });
      return ok({
        audit_event_id: 'event',
        effect: '',
        enabled: true,
        mode: 'selected',
        replayed: false,
        token: INITIAL.token!,
      });
    });
    settings.beginEdit();
    settings.edit(
      '{"schema_version":1,"include":[{"kind":"domain","domain":"EXAMPLE.COM"}]}'
    );
    expect(await settings.save()).toBe(true);
    expect(order).toEqual(['validate', 'save']);
    expect(settings.state.validation?.broad_rule_indices).toEqual([0]);
    expect(settings.state.canonicalized).toBe(true);
    expect(settings.state.draft).toBe(JSON.stringify(RULES, null, 2));
    expect(settings.canSave()).toBe(false);
  });

  it('drops an unsaved draft on discard, so the next edit starts from the current rules', () => {
    const { settings } = mount();
    settings.beginEdit();
    settings.edit('{"schema_version":1,"include":[]}');
    settings.beginEdit();
    expect(settings.state.draft).toBe('{"schema_version":1,"include":[]}');

    settings.discardEdit();
    expect(settings.state.editing).toBe(false);
    settings.beginEdit();
    expect(settings.state.draft).toBe(JSON.stringify(INITIAL.rules, null, 2));
    expect(settings.state.token).toEqual(INITIAL.token);
  });

  it('keeps a saved edit when leaving the editor', async () => {
    const { settings } = mount();
    settings.beginEdit();
    settings.edit('{"schema_version":1,"include":[]}');
    expect(await settings.save()).toBe(true);
    const saved = settings.state.draft;

    settings.discardEdit();
    expect(settings.state.saved).toBe(true);
    expect(settings.state.editing).toBe(true);
    expect(settings.state.draft).toBe(saved);
  });

  it('releases even a saved edit, so a later write elsewhere is not a conflict here', async () => {
    const { settings, setView } = mount();
    settings.beginEdit();
    settings.edit('{"schema_version":1,"include":[]}');
    expect(await settings.save()).toBe(true);
    setView({ ...INITIAL, token: SAVED.token });

    settings.release();
    expect(settings.state.editing).toBe(false);
    setView({
      ...INITIAL,
      token: { kind: 'legacy', fingerprint: 'written-by-another-editor' },
    });
    expect(settings.stale()).toBe(false);
  });

  it('keeps a preview run current when an unchanged draft is discarded', async () => {
    const { settings, source } = mount();
    const preview = {
      preview_id: 'run',
      context_id: 'context',
      created_at: '2026-01-01T00:00:00Z',
      expires_at: '2026-01-01T00:05:00Z',
      status: 'complete' as const,
      scanned_threads: 1,
      counts: {
        current: 1,
        proposed: 1,
        added: 0,
        removed: 0,
        retained: 1,
        denied: 0,
      },
    };
    vi.mocked(source.preview).mockResolvedValue(ok(null));
    vi.mocked(source.startPreview).mockResolvedValue(ok(preview));
    settings.beginEdit();
    await settings.inspectPreview();
    await settings.startPreview();
    expect(settings.state.previewDraft).toBe(settings.state.draft);

    settings.discardEdit();
    settings.beginEdit();
    expect(settings.state.previewDraft).toBe(settings.state.draft);
  });

  it('starts a new edit from the current rules after a saved one', async () => {
    const { settings, setView } = mount();
    settings.beginEdit();
    settings.edit('{"schema_version":1,"include":[]}');
    settings.beginEdit();
    expect(settings.state.draft).toBe('{"schema_version":1,"include":[]}');
    expect(await settings.save()).toBe(true);
    expect(settings.canSave()).toBe(false);
    const later = {
      ...INITIAL,
      include: undefined,
      rules: {
        schema_version: 1,
        include: [{ kind: 'address' as const, address: 'sam@example.com' }],
      },
      token: { kind: 'legacy' as const, fingerprint: 'third' },
    };
    setView(later);
    settings.beginEdit();
    expect(settings.state.draft).toBe(JSON.stringify(later.rules, null, 2));
    expect(settings.state.saved).toBe(false);
    expect(settings.stale()).toBe(false);
    settings.edit('{"schema_version":1,"include":[]}');
    expect(settings.canSave()).toBe(true);
  });

  it('keeps the saved rules while the view still shows what they replaced', async () => {
    const { settings, setView } = mount();
    settings.beginEdit();
    settings.edit('{"schema_version":1,"include":[]}');
    expect(await settings.save()).toBe(true);
    expect(settings.stale()).toBe(false);
    const saved = settings.state.draft;
    settings.beginEdit();
    expect(settings.state.draft).toBe(saved);
    expect(settings.state.token).toEqual({
      kind: 'legacy',
      fingerprint: 'second',
    });
    setView({ ...INITIAL, token: { kind: 'legacy', fingerprint: 'second' } });
    settings.beginEdit();
    expect(settings.state.saved).toBe(false);
    expect(settings.stale()).toBe(false);
  });

  it('does not count its own save as a change made elsewhere', async () => {
    const { settings, change, setView } = mount();
    let respond = (_: Awaited<ReturnType<EmailPolicySource['change']>>) => {};
    change.mockImplementation(
      () =>
        new Promise((resolve) => {
          respond = resolve;
        })
    );
    settings.beginEdit();
    settings.edit('{"schema_version":1,"include":[]}');
    const saving = settings.save();
    await vi.waitFor(() => expect(change).toHaveBeenCalled());
    // The refresh that follows the write reads its result first.
    setView({ ...INITIAL, token: SAVED.token });
    expect(settings.stale()).toBe(false);
    respond(ok(SAVED));
    expect(await saving).toBe(true);
    expect(settings.stale()).toBe(false);
  });

  it('does not count its own opt-in as a change made elsewhere', async () => {
    const { settings, change, setView } = mount();
    let respond = (_: Awaited<ReturnType<EmailPolicySource['change']>>) => {};
    change.mockImplementation(
      () =>
        new Promise((resolve) => {
          respond = resolve;
        })
    );
    settings.beginEdit();
    const opting = settings.changeMode('enable_all');
    setView({ ...INITIAL, mode: 'all', token: SAVED.token });
    expect(settings.stale()).toBe(false);
    respond(ok({ ...SAVED, mode: 'all' }));
    expect(await opting).toBe(true);
    expect(settings.stale()).toBe(false);
  });

  it('never reads a finished save as a change made elsewhere', async () => {
    const { settings, change, setView } = mount();
    change.mockImplementation(async () => {
      // The write's refresh reads the saved policy before the response.
      setView({ ...INITIAL, token: SAVED.token });
      return ok(SAVED);
    });
    const seen: boolean[] = [];
    createRoot((dispose) => {
      cleanups.push(dispose);
      createComputed(() => seen.push(settings.stale()));
    });
    settings.beginEdit();
    settings.edit('{"schema_version":1,"include":[]}');
    expect(await settings.save()).toBe(true);
    expect(seen).not.toContain(true);
  });

  it('does not count its own stop as a change made elsewhere, and ends the edit', () => {
    const { settings, setView } = mount();
    settings.beginEdit();
    settings.edit('{"schema_version":1,"include":[]}');
    settings.beginStop();
    setView({ ...INITIAL, enabled: false, token: SAVED.token });
    expect(settings.stale()).toBe(false);
    settings.endStop(true);
    expect(settings.stale()).toBe(false);
    expect(settings.state.editing).toBe(false);
    settings.beginEdit();
    expect(settings.state.token).toEqual(SAVED.token);
  });

  it('holds every other write while a stop is in flight, and a stop while one is', async () => {
    const { settings, change } = mount();
    settings.beginEdit();
    settings.edit('{"schema_version":1,"include":[]}');
    expect(settings.beginStop()).toBe(true);
    expect(settings.canSave()).toBe(false);
    expect(await settings.save()).toBe(false);
    expect(await settings.changeMode('enable_all')).toBe(false);
    expect(change).not.toHaveBeenCalled();
    settings.endStop(false);
    let respond = (_: Awaited<ReturnType<EmailPolicySource['change']>>) => {};
    change.mockImplementation(
      () =>
        new Promise((resolve) => {
          respond = resolve;
        })
    );
    const saving = settings.save();
    await vi.waitFor(() => expect(change).toHaveBeenCalled());
    expect(settings.beginStop()).toBe(false);
    respond(ok(SAVED));
    expect(await saving).toBe(true);
    expect(settings.beginStop()).toBe(true);
  });

  it('keeps the edit when its stop fails', () => {
    const { settings, setView } = mount();
    settings.beginEdit();
    const draft = '{"schema_version":1,"include":[]}';
    settings.edit(draft);
    settings.beginStop();
    expect(settings.state.stopping).toBe(true);
    expect(settings.mode()).toBe('selected');
    settings.endStop(false);
    expect(settings.state.stopping).toBe(false);
    expect(settings.mode()).toBe('selected');
    expect(settings.state.draft).toBe(draft);
    expect(settings.canSave()).toBe(true);
    setView({ ...INITIAL, token: SAVED.token });
    expect(settings.stale()).toBe(true);
  });

  it('holds the active mode while a stop is in flight even after the policy view reads off, then settles on confirm or failure', () => {
    const { settings, setView } = mount();
    expect(settings.mode()).toBe('selected');
    expect(settings.beginStop()).toBe(true);
    expect(settings.state.stopping).toBe(true);
    // Mid-mutation refresh can refetch GET /policy as disabled before stop settles.
    setView({ ...INITIAL, enabled: false, token: SAVED.token });
    expect(settings.mode()).toBe('selected');
    expect(settings.state.stopping).toBe(true);

    settings.endStop(true);
    expect(settings.state.stopping).toBe(false);
    expect(settings.mode()).toBe('off');

    // A failed stop clears the pending state and restores the confirmed mode.
    setView({ ...INITIAL, enabled: true, mode: 'all' });
    expect(settings.beginStop()).toBe(true);
    expect(settings.state.stopping).toBe(true);
    expect(settings.mode()).toBe('all');
    settings.endStop(false);
    expect(settings.state.stopping).toBe(false);
    expect(settings.mode()).toBe('all');
  });

  it('still reports a change made elsewhere while its save was in flight', async () => {
    const { settings, change, setView } = mount();
    let respond = (_: Awaited<ReturnType<EmailPolicySource['change']>>) => {};
    change.mockImplementation(
      () =>
        new Promise((resolve) => {
          respond = resolve;
        })
    );
    settings.beginEdit();
    settings.edit('{"schema_version":1,"include":[]}');
    const saving = settings.save();
    await vi.waitFor(() => expect(change).toHaveBeenCalled());
    setView({ ...INITIAL, token: { kind: 'legacy', fingerprint: 'third' } });
    respond(ok(SAVED));
    expect(await saving).toBe(true);
    expect(settings.stale()).toBe(true);
  });

  it('keeps invalid JSON and never sends it as a policy change', async () => {
    const { settings, validate, change } = mount();
    settings.beginEdit();
    settings.edit('{');
    expect(await settings.save()).toBe(false);
    expect(settings.state.draft).toBe('{');
    expect(settings.state.error).toBeTruthy();
    expect(validate).not.toHaveBeenCalled();
    expect(change).not.toHaveBeenCalled();
  });

  it('names the rule without a kind and never validates it, for save and preview alike', async () => {
    const { settings, source, validate, change } = mount();
    settings.beginEdit();
    settings.edit(
      '{"schema_version":1,"include":[{"kind":"domain","domain":"example.com"},{"domain":"example.org"}]}'
    );
    expect(await settings.save()).toBe(false);
    expect(settings.state.error).toBe(
      t('crm.policyRuleNeedsKind', { index: 2 })
    );

    await settings.inspectPreview();
    await settings.startPreview();
    expect(settings.state.previewError).toBe(
      t('crm.policyRuleNeedsKind', { index: 2 })
    );
    expect(validate).not.toHaveBeenCalled();
    expect(change).not.toHaveBeenCalled();
    expect(source.startPreview).not.toHaveBeenCalled();
  });

  it('keeps the last save through a failed stop and clears it once a stop succeeds', async () => {
    const { settings, validate } = mount();
    validate.mockResolvedValue(
      ok({
        rules: RULES,
        effect: '',
        inactive_rule_indices: [0],
        broad_rule_indices: [0],
      })
    );
    settings.beginEdit();
    expect(await settings.save()).toBe(true);

    expect(settings.beginStop()).toBe(true);
    settings.endStop(false);
    expect(settings.state.saved).toBe(true);
    expect(settings.canSave()).toBe(false);
    expect(settings.state.validation?.broad_rule_indices).toEqual([0]);

    expect(settings.beginStop()).toBe(true);
    settings.endStop(true);
    expect(settings.state.saved).toBe(false);
    expect(settings.state.validation).toBeUndefined();
  });

  it('shows the exact limit refusal and preserves the draft', async () => {
    const { settings, validate, change } = mount();
    validate.mockResolvedValue(
      err([
        {
          code: 'HTTP_ERROR',
          message: 'Contact discovery limit exceeded: 2000 addresses.',
        },
      ])
    );
    settings.beginEdit();
    const draft = settings.state.draft;
    expect(await settings.save()).toBe(false);
    expect(settings.state.error).toBe(
      'Contact discovery limit exceeded: 2000 addresses.'
    );
    expect(settings.state.draft).toBe(draft);
    expect(change).not.toHaveBeenCalled();
  });

  it('locks a stale decision and requires explicit comparison before another save', async () => {
    const { settings, source, change, setView } = mount();
    change.mockResolvedValue(
      err([{ code: 'CONFLICT', message: 'Consent changed' }])
    );
    settings.beginEdit();
    const draft = settings.state.draft;
    await settings.save();
    expect(settings.state.error).toBeUndefined();
    expect(settings.stale()).toBe(true);
    expect(settings.canSave()).toBe(false);
    expect(settings.state.draft).toBe(draft);
    expect(source.read).not.toHaveBeenCalled();
    await settings.save();
    expect(change).toHaveBeenCalledTimes(1);
    setView({ ...INITIAL, token: { kind: 'legacy', fingerprint: 'current' } });
    await settings.inspectCurrent();
    expect(settings.canSave()).toBe(false);
    settings.useReviewedDecision();
    expect(settings.canSave()).toBe(true);
    expect(settings.state.draft).toBe(draft);
    expect(change).toHaveBeenCalledTimes(1);
  });

  it('does not refresh a decision from an automatic background read', () => {
    const { settings, setView } = mount();
    settings.beginEdit();
    setView({ ...INITIAL, token: { kind: 'legacy', fingerprint: 'changed' } });
    expect(settings.stale()).toBe(true);
    expect(settings.state.token).toEqual(INITIAL.token);
  });

  it('gates all authoring and preview starts but leaves owner inspection available', async () => {
    const { settings, source, validate, change, setEnabled } = mount(false);
    settings.beginEdit();
    await settings.save();
    await settings.inspectPreview();
    await settings.startPreview();
    expect(validate).not.toHaveBeenCalled();
    expect(change).not.toHaveBeenCalled();
    expect(source.startPreview).not.toHaveBeenCalled();
    await settings.loadHistory();
    expect(source.history).toHaveBeenCalledOnce();
    setEnabled(true);
    expect(settings.canSave()).toBe(true);
    await settings.save();
    expect(change).toHaveBeenCalledOnce();
  });

  it('honors the server gate even when the frontend flag is on', async () => {
    const { settings, setView, change } = mount();
    setView({ ...INITIAL, authoring_available: false });
    settings.beginEdit();
    await settings.save();
    expect(change).not.toHaveBeenCalled();
  });

  it('does not activate when the gate or owner changes during validation', async () => {
    for (const transition of ['gate', 'account', 'disposed'] as const) {
      const { settings, validate, change, setEnabled, setScope, dispose } =
        mount();
      validate.mockImplementation(async () => {
        if (transition === 'gate') setEnabled(false);
        if (transition === 'account') setScope('another-session');
        if (transition === 'disposed') dispose();
        return ok({
          rules: RULES,
          effect: '',
          broad_rule_indices: [],
          inactive_rule_indices: [],
        });
      });
      settings.beginEdit();
      await settings.save();
      expect(change).not.toHaveBeenCalled();
    }
  });

  it('uses the observed preview slot without silently re-reading it', async () => {
    const { settings, source } = mount();
    const preview = {
      preview_id: 'observed',
      context_id: 'context',
      created_at: '2026-01-01T00:00:00Z',
      expires_at: '2026-01-01T00:05:00Z',
      status: 'running' as const,
      scanned_threads: 0,
      counts: {
        current: 0,
        proposed: 0,
        added: 0,
        removed: 0,
        retained: 0,
        denied: 0,
      },
    };
    vi.mocked(source.preview).mockResolvedValue(ok(preview));
    vi.mocked(source.startPreview).mockResolvedValue(
      err([{ code: 'CONFLICT', message: 'Preview changed' }])
    );
    settings.beginEdit();
    await settings.inspectPreview();
    await settings.startPreview();
    expect(settings.state.previewError).toBeUndefined();
    expect(source.preview).toHaveBeenCalledTimes(1);
    expect(source.startPreview).toHaveBeenCalledWith({
      rules: RULES,
      if_policy: INITIAL.token,
      if_preview_id: 'observed',
    });
    expect(settings.stale()).toBe(true);
    expect(settings.state.draft).toBe(JSON.stringify(RULES, null, 2));
  });

  it('revalidates a successful preview across retirement without replaying its POST', async () => {
    const { settings, source } = mount();
    const pending =
      Promise.withResolvers<
        Awaited<ReturnType<EmailPolicySource['startPreview']>>
      >();
    const started = Promise.withResolvers<void>();
    vi.mocked(source.startPreview).mockImplementation(() => {
      started.resolve();
      return pending.promise;
    });
    settings.beginEdit();
    await settings.inspectPreview();
    const attempt = settings.startPreview();
    await started.promise;
    await cacheSessionGeneration.transition(async () => {});
    pending.resolve(
      ok({
        preview_id: 'stale',
        context_id: 'context',
        status: 'complete',
        created_at: '2026-01-01T00:00:00Z',
        expires_at: '2026-01-01T00:05:00Z',
        scanned_threads: 1,
        counts: {
          current: 1,
          proposed: 1,
          added: 0,
          removed: 0,
          retained: 1,
          denied: 0,
        },
      })
    );
    await attempt;
    expect(source.startPreview).toHaveBeenCalledOnce();
    expect(source.preview).toHaveBeenCalledTimes(2);
    expect(settings.state.preview).toBeNull();
    expect(settings.state.previewDraft).toBeUndefined();
    expect(settings.state.draft).toBe(JSON.stringify(RULES, null, 2));
  });
});

/** A place that outlives each mount, as a split entry outlives its view. */
function keptEdits() {
  let stored: KeptPolicyEdit | undefined;
  return {
    stored: () => stored,
    slot: (): KeptValue<KeptPolicyEdit> => ({
      restored: stored,
      keep: (edit) => {
        stored = edit;
      },
    }),
  };
}

describe('an unsaved edit across a remount', () => {
  const DRAFT = '{"schema_version":1,"include":[]}';

  it('resumes the unsaved draft where the next mount opens the editor', () => {
    const place = keptEdits();
    const first = mount(true, { kept: place.slot() });
    first.settings.beginEdit();
    first.settings.edit(DRAFT);
    first.dispose();

    const { settings } = mount(true, { kept: place.slot() });
    settings.beginEdit();
    expect(settings.state.editing).toBe(true);
    expect(settings.state.draft).toBe(DRAFT);
    expect(settings.canSave()).toBe(true);
  });

  it('still reads a change made elsewhere meanwhile as one', () => {
    const place = keptEdits();
    const first = mount(true, { kept: place.slot() });
    first.settings.beginEdit();
    first.settings.edit(DRAFT);
    first.dispose();

    const { settings, setView } = mount(true, { kept: place.slot() });
    setView({
      ...INITIAL,
      token: { kind: 'legacy', fingerprint: 'elsewhere' },
    });
    settings.beginEdit();
    expect(settings.state.draft).toBe(DRAFT);
    expect(settings.stale()).toBe(true);
    expect(settings.canSave()).toBe(false);
  });

  it('keeps no edit that was opened and left as it started', () => {
    const place = keptEdits();
    const first = mount(true, { kept: place.slot() });
    first.settings.beginEdit();
    expect(place.stored()).toBeUndefined();
    first.settings.edit(DRAFT);
    first.settings.edit(JSON.stringify(INITIAL.rules, null, 2));
    expect(place.stored()).toBeUndefined();
  });

  it('starts over after a discarded or saved edit, and in another mailbox', async () => {
    const place = keptEdits();
    const discarded = mount(true, { kept: place.slot() });
    discarded.settings.beginEdit();
    discarded.settings.edit(DRAFT);
    discarded.settings.discardEdit();
    discarded.dispose();
    expect(mount(true, { kept: place.slot() }).settings.state.editing).toBe(
      false
    );

    const saved = mount(true, { kept: place.slot() });
    saved.settings.beginEdit();
    saved.settings.edit(DRAFT);
    expect(await saved.settings.save()).toBe(true);
    saved.dispose();
    expect(place.stored()).toBeUndefined();

    const other = mount(true, { kept: place.slot() });
    other.settings.beginEdit();
    other.settings.edit(DRAFT);
    other.dispose();
    const elsewhere = mount(true, {
      kept: place.slot(),
      scope: 'account-session-team-other-mailbox',
    });
    expect(elsewhere.settings.state.editing).toBe(false);
    expect(place.stored()).toBeUndefined();
  });
});

describe('rewriting the rules with Macro', () => {
  const REWRITTEN = {
    schema_version: 1,
    include: [
      { kind: 'domain' as const, domain: 'example.com' },
      { kind: 'domain' as const, domain: 'globex.example' },
    ],
  };

  function typeInto(settings: ReturnType<typeof mount>['settings']) {
    return vi.fn((draft: string) => {
      settings.edit(draft);
      return true;
    });
  }

  it('puts only rules that pass validation in the editor, and never saves them', async () => {
    const { settings, validate, change, rewrite } = mount();
    const validation: EmailRuleValidation = {
      rules: REWRITTEN,
      effect: '',
      broad_rule_indices: [1],
      inactive_rule_indices: [],
    };
    rewrite.mockResolvedValue(ok(REWRITTEN));
    validate.mockResolvedValue(ok(validation));
    settings.beginEdit();
    const replaceDraft = typeInto(settings);

    const result = await settings.rewrite('Also share Globex', replaceDraft);

    expect(result.isOk()).toBe(true);
    expect(rewrite).toHaveBeenCalledWith(
      expect.objectContaining({
        instruction: 'Also share Globex',
        rules: RULES,
      })
    );
    expect(validate).toHaveBeenCalledWith(JSON.stringify(REWRITTEN));
    expect(settings.state.draft).toBe(JSON.stringify(REWRITTEN, null, 2));
    expect(settings.state.validation?.broad_rule_indices).toEqual([1]);
    expect(settings.state.rewriting).toBe(false);
    expect(settings.canSave()).toBe(true);
    expect(change).not.toHaveBeenCalled();
  });

  it('keeps the draft and passes the refusal on when validation rejects the rewritten rules', async () => {
    const { settings, validate, rewrite } = mount();
    rewrite.mockResolvedValue(ok(REWRITTEN));
    validate.mockResolvedValue(
      err([
        {
          code: 'HTTP_ERROR',
          message:
            'domain rules require a company domain, not a public suffix or personal provider',
        },
      ])
    );
    settings.beginEdit();
    const before = settings.state.draft;
    const replaceDraft = typeInto(settings);

    const result = await settings.rewrite('Share gmail.com', replaceDraft);

    expect(result._unsafeUnwrapErr()).toEqual({
      kind: 'invalid',
      message:
        'domain rules require a company domain, not a public suffix or personal provider',
    });
    expect(replaceDraft).not.toHaveBeenCalled();
    expect(settings.state.draft).toBe(before);
    expect(settings.canSave()).toBe(true);
  });

  it('unlocks the editor on discard and drops the rewrite that returns later', async () => {
    const { settings, validate, rewrite } = mount();
    type Answer = Awaited<ReturnType<EmailPolicySource['rewrite']>>;
    const answers: ((value: Answer) => void)[] = [];
    rewrite.mockImplementation(
      () =>
        new Promise<Answer>((resolve) => {
          answers.push(resolve);
        })
    );
    validate.mockResolvedValue(
      ok({
        rules: REWRITTEN,
        effect: '',
        broad_rule_indices: [],
        inactive_rule_indices: [],
      })
    );
    settings.beginEdit();
    const replaceDraft = typeInto(settings);

    const cancelled = settings.rewrite('Also share Globex', replaceDraft);
    settings.discardEdit();
    expect(settings.state.rewriting).toBe(false);
    settings.beginEdit();
    expect(settings.state.draft).toBe(JSON.stringify(INITIAL.rules, null, 2));

    const next = settings.rewrite('Also share Initech', replaceDraft);
    answers[0](ok(REWRITTEN));
    expect((await cancelled)._unsafeUnwrapErr()).toEqual({ kind: 'stale' });
    expect(replaceDraft).not.toHaveBeenCalled();
    expect(settings.state.rewriting).toBe(true);

    answers[1](ok(REWRITTEN));
    expect((await next).isOk()).toBe(true);
    expect(replaceDraft).toHaveBeenCalledOnce();
    expect(settings.state.rewriting).toBe(false);
  });

  it('asks Macro nothing while the draft is not a rule set', async () => {
    const { settings, rewrite } = mount();
    settings.beginEdit();
    settings.edit('{"schema_version":1,');

    const result = await settings.rewrite('Share Globex', typeInto(settings));

    expect(result._unsafeUnwrapErr()).toEqual({ kind: 'invalid_draft' });
    expect(rewrite).not.toHaveBeenCalled();
  });

  it('holds the draft and Save while Macro rewrites, and drops a result after the editor closed', async () => {
    const { settings, rewrite } = mount();
    const pending =
      Promise.withResolvers<Awaited<ReturnType<typeof rewrite>>>();
    rewrite.mockReturnValue(pending.promise);
    settings.beginEdit();
    const before = settings.state.draft;
    const replaceDraft = vi.fn(() => false);

    const attempt = settings.rewrite('Share Globex', replaceDraft);
    expect(settings.state.rewriting).toBe(true);
    expect(settings.canSave()).toBe(false);
    settings.edit('{"schema_version":1,"include":[]}');
    expect(settings.state.draft).toBe(before);

    pending.resolve(ok(REWRITTEN));
    expect((await attempt)._unsafeUnwrapErr()).toEqual({ kind: 'stale' });
    expect(settings.state.draft).toBe(before);
    expect(settings.state.rewriting).toBe(false);
  });
});

describe('emailSharingMode', () => {
  it('returns off whenever sharing is disabled, even if a prior mode was selected', () => {
    expect(emailSharingMode(undefined)).toBe('off');
    expect(emailSharingMode({ enabled: false, mode: 'all' })).toBe('off');
    expect(emailSharingMode({ enabled: false, mode: 'selected' })).toBe('off');
  });

  it('distinguishes active all-mail and selected-by-rules modes', () => {
    expect(emailSharingMode({ enabled: true, mode: 'all' })).toBe('all');
    expect(emailSharingMode({ enabled: true, mode: 'selected' })).toBe(
      'selected'
    );
  });
});

describe('partitionBlockedDomains', () => {
  it('separates archived-company domains for admins while keeping original order', () => {
    const result = partitionBlockedDomains(
      ['alpha.example', 'beta.example', 'gamma.example', 'delta.example'],
      { 'alpha.example': 'co-1', 'gamma.example': 'co-2' },
      true
    );
    expect(result).toEqual({
      regular: ['beta.example', 'delta.example'],
      archived: ['alpha.example', 'gamma.example'],
    });
  });

  it('leaves every domain in regular when archived grouping is off', () => {
    const result = partitionBlockedDomains(
      ['alpha.example', 'beta.example'],
      { 'alpha.example': 'co-1' },
      false
    );
    expect(result).toEqual({
      regular: ['alpha.example', 'beta.example'],
      archived: [],
    });
  });
});
