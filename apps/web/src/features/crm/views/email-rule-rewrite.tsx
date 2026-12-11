import { DraftReplyInput } from '@app/features/email-thread/components/draft-reply-input';
import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowsClockwiseIcon from '@icon/system/regular/arrows-clockwise.svg';
import { Button } from '@ui';
import {
  type Accessor,
  createSignal,
  type JSX,
  onCleanup,
  Show,
} from 'solid-js';
import { match } from 'ts-pattern';
import {
  MAX_PERSON_NAME_LOOKUPS,
  MAX_RULE_LOOKUPS,
  type RecordRuleKind,
  type RuleRewriteError,
} from '../core/email-rule-rewrite';
import type { EmailPolicySettings } from '../primitives/email-policy-settings';

type RewriteState =
  | { phase: 'closed' }
  | { phase: 'editing' | 'writing'; instruction: string }
  | { phase: 'error'; instruction: string; message: string };

function notFound(rule: RecordRuleKind, value: string) {
  return match(rule)
    .with('contact', () => t('crm.policyRewriteNoPerson', { value }))
    .with('company', () => t('crm.policyRewriteNoCompany', { value }))
    .with('thread', () => t('crm.policyRewriteNoThread', { value }))
    .exhaustive();
}

function ambiguous(rule: RecordRuleKind, value: string) {
  return match(rule)
    .with('contact', () => t('crm.policyRewriteManyPeople', { value }))
    .with('company', () => t('crm.policyRewriteManyCompanies', { value }))
    .with('thread', () => t('crm.policyRewriteManyThreads', { value }))
    .exhaustive();
}

/** What the row says about a rewrite that changed nothing; none to close it. */
function rewriteMessage(error: RuleRewriteError): string | undefined {
  return match(error)
    .with({ kind: 'stale' }, () => undefined)
    .with(
      { kind: 'unavailable' },
      { kind: 'unreadable' },
      { kind: 'usage_limit' },
      () => t('crm.policyRewriteFailed')
    )
    .with({ kind: 'invalid_draft' }, () => t('crm.policyInvalidJson'))
    .with({ kind: 'unresolved' }, { kind: 'invalid' }, ({ message }) => message)
    .with({ kind: 'not_found' }, ({ rule, value }) => notFound(rule, value))
    .with({ kind: 'ambiguous' }, ({ rule, value }) => ambiguous(rule, value))
    .with({ kind: 'too_many' }, () =>
      t('crm.policyRewriteTooMany', { count: MAX_RULE_LOOKUPS })
    )
    .with({ kind: 'too_many_people' }, () =>
      t('crm.policyRewriteTooManyPeople', { count: MAX_PERSON_NAME_LOOKUPS })
    )
    .with({ kind: 'unchanged' }, () => t('crm.policyRewriteUnchanged'))
    .exhaustive();
}

/**
 * Mail's inline Rewrite for the rules editor: the same instruction row, in
 * place of `children` while it is open. The rewritten rules replace the
 * field's text as an edit, so undo takes them back; nothing is saved.
 */
export function EmailRuleRewrite(props: {
  settings: EmailPolicySettings;
  field: Accessor<HTMLTextAreaElement | undefined>;
  children: JSX.Element;
}) {
  const [rewrite, setRewrite] = createSignal<RewriteState>({
    phase: 'closed',
  });
  let mounted = true;
  onCleanup(() => {
    mounted = false;
  });
  const instruction = () => {
    const current = rewrite();
    return current.phase === 'closed' ? '' : current.instruction;
  };

  const errorMessage = () => {
    const current = rewrite();
    return current.phase === 'error' ? current.message : undefined;
  };

  const close = () => {
    setRewrite({ phase: 'closed' });
    props.field()?.focus();
  };

  const replaceDraft = (draft: string) => {
    const field = props.field();
    if (!mounted || !field?.isConnected) return false;
    field.focus();
    // Typed in, so the field's own undo takes the rewrite back; when something
    // else holds focus, the draft is set without undo instead.
    if (document.activeElement === field) {
      field.select();
      document.execCommand('insertText', false, draft);
    }
    if (field.value !== draft) props.settings.edit(draft);
    return true;
  };

  const submit = async (text: string) => {
    if (!text || rewrite().phase === 'writing') return;
    setRewrite({ phase: 'writing', instruction: text });
    const result = await props.settings.rewrite(text, replaceDraft);
    if (!mounted) return;
    if (result.isOk()) return setRewrite({ phase: 'closed' });
    const message = rewriteMessage(result.error);
    if (message === undefined) return setRewrite({ phase: 'closed' });
    setRewrite({ phase: 'error', instruction: text, message });
  };

  return (
    <Show
      when={rewrite().phase !== 'closed'}
      fallback={
        <div class="flex min-w-0 flex-wrap items-center gap-2">
          {props.children}
          <Show when={props.settings.canAuthor()}>
            <Button
              variant="ghost"
              size="sm"
              class="ml-auto"
              tooltip={t('crm.policyRewriteHint')}
              disabled={
                props.settings.state.busy || props.settings.state.rewriting
              }
              onClick={() => setRewrite({ phase: 'editing', instruction: '' })}
            >
              <ArrowsClockwiseIcon class="size-3.5" />
              {t('crm.policyRewrite')}
            </Button>
          </Show>
        </div>
      }
    >
      <div class="rounded-xl border border-edge-muted px-3 py-1.5">
        <DraftReplyInput
          placeholder={t('crm.policyRewriteInstruction')}
          submitLabel={t('crm.policyRewrite')}
          writingLabel={t('crm.policyRewriting')}
          instruction={instruction()}
          writing={rewrite().phase === 'writing'}
          error={errorMessage()}
          disabled={props.settings.state.busy}
          onCancel={close}
          onSubmit={(text) => fireAndForget(submit(text), 'crm-rule-rewrite')}
        />
      </div>
    </Show>
  );
}
