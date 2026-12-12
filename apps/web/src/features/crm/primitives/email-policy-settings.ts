import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { startUiOperation } from '@app/observability/ui-operation';
import { deepEqual } from '@core/util/compareUtils';
import type { ResultError } from '@core/util/result';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import type { Span } from '@macro-inc/observability';
import { err, ok, Result } from 'neverthrow';
import { type Accessor, createEffect, on, onCleanup } from 'solid-js';
import { createStore } from 'solid-js/store';
import { match } from 'ts-pattern';
import type {
  EmailPolicyAudit,
  EmailPolicyCommand,
  EmailPolicyRevision,
  EmailPolicySource,
  EmailPolicyToken,
  EmailPolicyView,
  EmailPreviewView,
  EmailRuleSet,
  EmailRuleValidation,
} from '../context/email-policy';
import type { KeptValue } from '../context/settings-place';
import {
  type EmailSharingMode,
  emailSharingMode,
  firstRuleWithoutKind,
} from '../core/email-policy';
import {
  parseEmailRuleSet,
  type RuleRewriteError,
} from '../core/email-rule-rewrite';

type SettingsState = {
  draft: string;
  token?: EmailPolicyToken;
  editing: boolean;
  busy: boolean;
  /** Macro is rewriting the draft; it stays as it is until the result. */
  rewriting: boolean;
  /** One of this editor's own policy writes is in flight. */
  writing: boolean;
  /** Stopping sharing is in flight; keep the row out of "Sharing off" until confirmed. */
  stopping: boolean;
  /** Mode shown before stop began so mid-refresh policy reads do not flip the row early. */
  stoppingFrom?: EmailSharingMode;
  /** The mailbox being stopped, which may be a list row other than this policy's. */
  stoppingLinkId?: string;
  conflict: boolean;
  error?: string;
  validation?: EmailRuleValidation;
  canonicalized: boolean;
  saved: boolean;
  reviewed?: EmailPolicyView;
  preview?: EmailPreviewView | null;
  previewInspected: boolean;
  previewDraft?: string;
  previewError?: string;
  history: EmailPolicyAudit[];
  historyLoaded: boolean;
  historyError?: string;
  before?: string | null;
  revision?: EmailPolicyRevision | null;
  revisionLoaded: boolean;
};

const EMPTY_RULES = { schema_version: 1, include: [] };
/**
 * How a rewrite ends for telemetry: refusals the row explains are shown
 * results, a result for an editor that moved on is cancelled, and only a
 * failed or unreadable request is an error.
 */
function rewriteOutcome(
  error: RuleRewriteError
): 'shown' | 'cancelled' | 'error' {
  return match(error)
    .with({ kind: 'stale' }, () => 'cancelled' as const)
    .with(
      { kind: 'unavailable' },
      { kind: 'unreadable' },
      { kind: 'usage_limit' },
      () => 'error' as const
    )
    .with(
      { kind: 'invalid_draft' },
      { kind: 'unresolved' },
      { kind: 'not_found' },
      { kind: 'ambiguous' },
      { kind: 'too_many' },
      { kind: 'too_many_people' },
      { kind: 'unchanged' },
      { kind: 'invalid' },
      () => 'shown' as const
    )
    .exhaustive();
}

const parseJson = Result.fromThrowable((json: string): unknown =>
  JSON.parse(json)
);

/** A changed, unsaved edit, with the policy scope and version it started from. */
export type KeptPolicyEdit = {
  scope: string;
  draft: string;
  token?: EmailPolicyToken;
};

/**
 * A decision is pinned when editing starts, not whenever a query refreshes.
 * With `kept`, an unsaved edit outlives a remount: a new mount in the same
 * scope resumes it against the version it started from, so a change made
 * elsewhere meanwhile still reads as one.
 */
export function createEmailPolicySettings(
  source: EmailPolicySource,
  gate: Accessor<boolean>,
  previewActive: Accessor<boolean> = () => false,
  kept?: KeptValue<KeptPolicyEdit>
) {
  const owner = source.scope();
  const resumed =
    owner && kept?.restored?.scope === owner ? kept.restored : undefined;
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });
  const current = () => !disposed && !!owner && source.scope() === owner;
  const policy = () => (source.query.isPending ? undefined : source.query.data);
  const mode = () =>
    state.stopping && state.stoppingFrom
      ? state.stoppingFrom
      : emailSharingMode(policy());
  const canAuthor = () =>
    current() && gate() && !!policy()?.authoring_available;
  const previewQuery = source.createPreview(previewActive);
  usePending('crm.email_policy.preview.load', () => previewQuery.isLoading);
  const [state, setState] = createStore<SettingsState>({
    draft: resumed?.draft ?? '',
    token: resumed?.token,
    editing: !!resumed,
    busy: false,
    rewriting: false,
    writing: false,
    stopping: false,
    conflict: false,
    canonicalized: false,
    saved: false,
    previewInspected: false,
    history: [],
    historyLoaded: false,
    revisionLoaded: false,
  });
  // The rules an edit started from; an edit left as it started is not kept.
  let started: string | undefined;
  if (kept)
    createEffect(
      on(
        (): KeptPolicyEdit | undefined =>
          owner && state.editing && !state.saved && state.draft !== started
            ? { scope: owner, draft: state.draft, token: state.token }
            : undefined,
        (edit) => kept.keep(edit)
      )
    );
  // The policy the last save replaced, which the view shows until it reads
  // the saved one again.
  let replaced: EmailPolicyToken | undefined;
  // Counts discarded edits, so a rewrite started in one never lands in, or
  // unlocks, the next.
  let discarded = 0;

  // The view reads a write's result before the write's own response returns,
  // and keeps the policy a save replaced when its refresh fails. Neither is a
  // change made elsewhere; a write that one did overtake is refused by the
  // server, through if_policy.
  const stale = () => {
    if (state.conflict) return true;
    const seen = policy()?.token;
    return (
      state.editing &&
      !state.writing &&
      !!state.token &&
      !!seen &&
      !deepEqual(state.token, seen) &&
      !deepEqual(seen, replaced)
    );
  };
  const canSave = () =>
    canAuthor() &&
    !!state.token &&
    !state.busy &&
    !state.rewriting &&
    !stale() &&
    !state.saved;

  const preview = () =>
    !previewQuery.isPending ? previewQuery.data : state.preview;
  const previewInspected = () =>
    previewQuery.isSuccess || state.previewInspected;

  function failure(
    errors: ResultError[],
    target: 'error' | 'previewError' = 'error'
  ) {
    if (errors.some((e) => e.code === 'CONFLICT')) {
      setState(target, undefined);
      setState('conflict', true);
      return;
    }
    setState(target, errors.map((e) => e.message).join('\n'));
  }

  function beginEdit() {
    if (!current() || state.busy) return;
    const view = policy();
    if (!view) return;
    // A draft survives moving between the editor and its preview. A saved one
    // is finished once the view has read past what it replaced: editing again
    // starts from the current rules and token.
    if (state.editing && (!state.saved || deepEqual(view.token, replaced)))
      return;
    started = JSON.stringify(view.rules ?? EMPTY_RULES, null, 2);
    setState({
      draft: started,
      token: view.token ?? undefined,
      editing: true,
      conflict: false,
      error: undefined,
      validation: undefined,
      saved: false,
      reviewed: undefined,
    });
  }

  /**
   * Leaving the editor by Cancel or Back drops its unsaved draft, so opening
   * it again starts from the current rules. Moving to the editor's preview or
   * rule format keeps the draft, and a saved edit stays as `beginEdit` leaves
   * it.
   */
  function discardEdit() {
    if (!current() || state.busy || state.saved) return;
    discarded += 1;
    setState({
      editing: false,
      draft: '',
      token: undefined,
      rewriting: false,
      conflict: false,
      error: undefined,
      validation: undefined,
      canonicalized: false,
      reviewed: undefined,
    });
  }

  /**
   * Ends this editor's edit, saved or not, before another editor of the same
   * policy writes, so that write isn't read here as a change made elsewhere.
   */
  function release() {
    if (!current() || state.busy) return;
    discarded += 1;
    setState({
      editing: false,
      draft: '',
      token: undefined,
      saved: false,
      rewriting: false,
      conflict: false,
      error: undefined,
      validation: undefined,
      canonicalized: false,
      reviewed: undefined,
    });
  }

  function edit(draft: string) {
    if (!current() || state.busy || state.rewriting) return;
    setState({
      draft,
      saved: false,
      validation: undefined,
      canonicalized: false,
      error: undefined,
    });
  }

  async function save() {
    if (!canSave()) return false;
    const operation = startUiOperation('crm.email_policy.save', {
      attributes: { 'crm.mailbox.id': policy()?.link_id ?? '' },
    });
    try {
      const saved = await operation.run(() => saveDecision(operation.span));
      if (saved) operation.afterPaint();
      else operation.finish('error');
      return saved;
    } catch (error) {
      operation.span.error('CRM policy save failed');
      operation.finish('error');
      throw error;
    }
  }

  async function saveDecision(parent: Span) {
    const token = state.token;
    if (!token) return false;
    const draft = state.draft;
    const parsed = parseJson(draft);
    if (parsed.isErr()) {
      setState('error', t('crm.policyInvalidJson'));
      return false;
    }
    const ruleWithoutKind = firstRuleWithoutKind(parsed.value);
    if (ruleWithoutKind) {
      setState(
        'error',
        t('crm.policyRuleNeedsKind', { index: ruleWithoutKind })
      );
      return false;
    }
    setState({ busy: true, error: undefined, validation: undefined });
    const validated = await parent.span('crm.email_policy.validate', () =>
      source.validate(draft)
    );
    if (!current()) return false;
    if (validated.isErr()) {
      failure(validated.error);
      setState('busy', false);
      return false;
    }
    setState({
      validation: validated.value,
      canonicalized: !deepEqual(parsed.value, validated.value.rules),
    });
    // Validation is read-only. A gate, account or decision change during it
    // must prevent the following activation, even when validation succeeded.
    if (!canAuthor() || stale() || draft !== state.draft) {
      setState('busy', false);
      return false;
    }
    setState('writing', true);
    const result = await parent.run(() =>
      source.change({
        change: { action: 'replace_rules', rules: validated.value.rules },
        if_policy: token,
        request_id: crypto.randomUUID(),
      })
    );
    if (!current()) return false;
    if (result.isErr()) {
      setState({ busy: false, writing: false });
      failure(result.error);
      // An uncertain write may have committed. Inspect before another decision,
      // rather than create a new idempotency key and submit the old intent.
      if (
        result.error.some((e) =>
          [
            'NETWORK_ERROR',
            'SERVER_ERROR',
            'UNKNOWN',
            'UNKNOWN_ERROR',
          ].includes(e.code)
        )
      )
        setState('conflict', true);
      return false;
    }
    replaced = token;
    setState({
      busy: false,
      writing: false,
      saved: true,
      token: result.value.token,
      draft: JSON.stringify(validated.value.rules, null, 2),
      previewDraft: undefined,
      historyLoaded: false,
    });
    return true;
  }

  /**
   * Has Macro change the draft as `instruction` asks. The rewritten rules pass
   * the same validation as a save before `replaceDraft` puts them in the
   * editor, which answers whether it did; nothing is saved or previewed.
   */
  async function rewrite(
    instruction: string,
    replaceDraft: (draft: string) => boolean
  ): Promise<Result<void, RuleRewriteError>> {
    if (!canAuthor() || state.busy || state.rewriting || stale())
      return err({ kind: 'stale' });
    const draft = state.draft;
    const rules = parseEmailRuleSet(draft);
    if (!rules) return err({ kind: 'invalid_draft' });
    const operation = startUiOperation('crm.email_policy.rewrite', {
      attributes: { 'crm.mailbox.id': policy()?.link_id ?? '' },
    });
    const edit = discarded;
    const live = () => current() && discarded === edit;
    setState('rewriting', true);
    let result: Result<void, RuleRewriteError>;
    try {
      result = await operation.run(() =>
        rewriteDecision(
          instruction,
          draft,
          rules,
          replaceDraft,
          live,
          operation.span
        )
      );
    } finally {
      if (live()) setState('rewriting', false);
    }
    if (result.isErr())
      operation.span.setAttr('crm.rule.rewrite_error', result.error.kind);
    const outcome = result.isOk() ? 'shown' : rewriteOutcome(result.error);
    if (outcome === 'shown') operation.afterPaint();
    else operation.finish(outcome);
    return result;
  }

  async function rewriteDecision(
    instruction: string,
    draft: string,
    rules: EmailRuleSet,
    replaceDraft: (draft: string) => boolean,
    live: () => boolean,
    parent: Span
  ): Promise<Result<void, RuleRewriteError>> {
    const rewritten = await source.rewrite({ instruction, rules, parent });
    if (!live()) return err({ kind: 'stale' });
    if (rewritten.isErr()) return err(rewritten.error);
    const validated = await parent.span('crm.email_policy.validate', () =>
      source.validate(JSON.stringify(rewritten.value))
    );
    if (!live()) return err({ kind: 'stale' });
    // The editor takes edits again before the rewrite is typed into it.
    setState('rewriting', false);
    if (validated.isErr())
      return err({
        kind: 'invalid',
        message: validated.error.map((e) => e.message).join('\n'),
      });
    if (!canAuthor() || stale() || state.busy || draft !== state.draft)
      return err({ kind: 'stale' });
    if (!replaceDraft(JSON.stringify(validated.value.rules, null, 2)))
      return err({ kind: 'stale' });
    setState('validation', validated.value);
    return ok(undefined);
  }

  async function changeMode(action: 'enable_all' | 'withdraw') {
    if (
      !current() ||
      state.busy ||
      stale() ||
      (action === 'enable_all' && !canAuthor())
    )
      return false;
    const token = state.token ?? policy()?.token;
    if (!token) return false;
    setState({ busy: true, writing: true, error: undefined });
    const command: EmailPolicyCommand = {
      change: { action },
      if_policy: token,
      request_id: crypto.randomUUID(),
    };
    const result = await source.change(command);
    if (!current()) return false;
    if (result.isErr()) {
      setState({ busy: false, writing: false });
      failure(result.error);
      return false;
    }
    setState({
      busy: false,
      writing: false,
      token: result.value.token,
      editing: false,
      saved: false,
      previewDraft: undefined,
      historyLoaded: false,
    });
    return true;
  }

  /**
   * Stopping sharing is this editor's own write, and ends its edit. Like any
   * write it waits for the one in flight and holds the next, so no save sends
   * the policy the stop replaces.
   */
  function beginStop(linkId?: string | null) {
    if (!current() || state.busy) return false;
    setState({
      busy: true,
      writing: true,
      stopping: true,
      stoppingFrom: emailSharingMode(policy()),
      stoppingLinkId: linkId ?? undefined,
    });
    return true;
  }

  function endStop(stopped: boolean) {
    if (!current()) return;
    if (!stopped)
      return setState({
        busy: false,
        writing: false,
        stopping: false,
        stoppingFrom: undefined,
        stoppingLinkId: undefined,
      });
    setState({
      busy: false,
      writing: false,
      stopping: false,
      stoppingFrom: undefined,
      stoppingLinkId: undefined,
      editing: false,
      conflict: false,
      saved: false,
      error: undefined,
      validation: undefined,
      reviewed: undefined,
      previewDraft: undefined,
    });
  }

  async function inspectCurrent() {
    if (!current() || state.busy) return;
    setState({ busy: true, error: undefined, reviewed: undefined });
    const result = await source.read();
    if (!current()) return;
    setState('busy', false);
    if (result.isErr()) return failure(result.error);
    setState('reviewed', result.value);
  }

  function useReviewedDecision() {
    const view = state.reviewed;
    if (
      !current() ||
      state.busy ||
      !view?.token ||
      !deepEqual(view.token, policy()?.token)
    )
      return false;
    // Only this explicit comparison action admits a fresh token. Keep the draft.
    setState({
      token: view.token,
      conflict: false,
      saved: false,
      reviewed: undefined,
      error: undefined,
    });
    return true;
  }

  async function inspectPreview() {
    if (!current() || state.busy) return;
    setState({ busy: true, previewError: undefined });
    const result = await source.preview();
    if (!current()) return;
    setState('busy', false);
    if (result.isErr()) return failure(result.error, 'previewError');
    if (result.value?.preview_id !== state.preview?.preview_id)
      setState('previewDraft', undefined);
    setState({ preview: result.value, previewInspected: true });
  }

  async function startPreview() {
    const operation = startUiOperation('crm.email_policy.preview.start');
    try {
      await operation.run(() => startPreviewDecision(operation.span));
      if (state.previewError || stale()) operation.finish('error');
      else operation.afterPaint();
    } catch (error) {
      operation.span.error('CRM policy preview failed');
      operation.finish('error');
      throw error;
    }
  }

  async function startPreviewDecision(parent: Span) {
    if (
      !canAuthor() ||
      state.busy ||
      stale() ||
      !previewInspected() ||
      !state.token
    )
      return;
    const token = state.token;
    const draft = state.draft;
    const observedId = preview()?.preview_id ?? null;
    const parsed = parseJson(draft);
    if (parsed.isErr()) {
      setState('previewError', t('crm.policyInvalidJson'));
      return;
    }
    const ruleWithoutKind = firstRuleWithoutKind(parsed.value);
    if (ruleWithoutKind) {
      setState(
        'previewError',
        t('crm.policyRuleNeedsKind', { index: ruleWithoutKind })
      );
      return;
    }
    setState({ busy: true, previewError: undefined });
    const validated = await parent.span('crm.email_policy.validate', () =>
      source.validate(draft)
    );
    if (!current()) return;
    if (validated.isErr()) {
      failure(validated.error, 'previewError');
      setState('busy', false);
      return;
    }
    if (!canAuthor() || stale()) {
      setState('busy', false);
      return;
    }
    const generation = cacheSessionGeneration.capture();
    const result = await parent.run(() =>
      source.startPreview({
        if_policy: token,
        if_preview_id: observedId,
        rules: validated.value.rules,
      })
    );
    if (!current()) return;
    setState('busy', false);
    if (result.isErr()) return failure(result.error, 'previewError');
    // The POST succeeded; re-read its result after retirement instead of
    // publishing old response content or replaying the command.
    if (!cacheSessionGeneration.isCurrent(generation)) {
      await parent.run(() => inspectPreview());
      return;
    }
    setState({ preview: result.value, previewDraft: draft });
  }

  async function cancelPreview() {
    const id = preview()?.preview_id;
    if (!current() || state.busy || !id) return;
    setState({ busy: true, previewError: undefined });
    const result = await source.cancelPreview(id);
    if (!current()) return;
    setState('busy', false);
    if (result.isErr()) return failure(result.error, 'previewError');
    await inspectPreview();
  }

  async function loadHistory(older = false) {
    if (!current() || state.busy || (older && !state.before)) return;
    setState({ busy: true, historyError: undefined });
    const result = await source.history(
      older ? (state.before ?? undefined) : undefined
    );
    if (!current()) return;
    setState('busy', false);
    if (result.isErr()) {
      setState('historyError', result.error.map((e) => e.message).join('\n'));
      return;
    }
    const events = older
      ? [...state.history, ...result.value.events]
      : result.value.events;
    setState({
      history: events.filter(
        (event, index) =>
          events.findIndex(
            (other) => other.entry.event_id === event.entry.event_id
          ) === index
      ),
      before: result.value.next_cursor,
      historyLoaded: true,
    });
  }

  async function loadRevision(revision: number) {
    if (!current() || state.busy) return;
    setState({
      busy: true,
      revisionLoaded: false,
      revision: undefined,
      historyError: undefined,
    });
    const result = await source.revision(revision);
    if (!current()) return;
    setState('busy', false);
    if (result.isErr()) {
      setState('historyError', result.error.map((e) => e.message).join('\n'));
      return;
    }
    setState({ revision: result.value, revisionLoaded: true });
  }

  return {
    state,
    createRuleName: source.createRuleName,
    policy,
    mode,
    canAuthor,
    canSave,
    stale,
    beginEdit,
    discardEdit,
    release,
    edit,
    save,
    rewrite,
    changeMode,
    beginStop,
    endStop,
    inspectCurrent,
    useReviewedDecision,
    inspectPreview,
    startPreview,
    cancelPreview,
    loadHistory,
    loadRevision,
    preview,
    previewInspected,
    previewFailed: () => previewQuery.isError,
    previewIsCurrent: () =>
      state.previewDraft === state.draft &&
      !stale() &&
      preview()?.preview_id === state.preview?.preview_id &&
      preview()?.status !== 'stale',
  };
}

export type EmailPolicySettings = ReturnType<typeof createEmailPolicySettings>;
