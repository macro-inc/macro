import { t } from '@app/lib/i18n';
import { type Accessor, createMemo, createSignal } from 'solid-js';
import { match } from 'ts-pattern';
import type {
  RecordPrivacyCommands,
  RecordPrivacySource,
} from '../context/crm-sources';
import type {
  PrivacyRefusal,
  RecordPrivacy,
  RecordPrivacyAnswer,
  RecordPrivacyKind,
} from '../core/record-privacy';

export type RecordPrivacyDependencies = {
  createSource(
    record: Accessor<{ kind: RecordPrivacyKind; id: string }>,
    enabled: Accessor<boolean>
  ): RecordPrivacySource;
  commands: RecordPrivacyCommands;
  feedback: { failure(message: string): void };
};

/** What the Team / Just me menu shows. */
export type RecordPrivacyMenuState =
  | { kind: 'loading' }
  | { kind: 'error' }
  | { kind: 'ready'; answer: RecordPrivacyAnswer };

/** Why a choice can't be made, in words that name no one. */
export function privacyRefusalMessage(refusal: PrivacyRefusal): string {
  return match(refusal)
    .with('inherited', () => t('crmRecord.privacyInherited'))
    .with('shared_with_others', () => t('crmRecord.privacySharedWithOthers'))
    .with('no_ownership_evidence', () => t('crmRecord.privacyNotYours'))
    .exhaustive();
}

/**
 * A record's Team / Just me control. Nothing is read until its menu opens,
 * and each open reads again. A refused change says why and keeps the control:
 * the server also answers off when its flag check times out, so one off answer
 * doesn't mean private records are off for the viewer.
 */
export function createRecordPrivacyControl(
  deps: RecordPrivacyDependencies,
  record: Accessor<{ kind: RecordPrivacyKind; id: string }>
) {
  const [open, setOpen] = createSignal(false);
  const source = deps.createSource(record, open);

  const state = createMemo((): RecordPrivacyMenuState => {
    const answer = source.answer();
    if (answer) return { kind: 'ready', answer };
    if (source.failed()) return { kind: 'error' };
    return { kind: 'loading' };
  });

  /** Why `visibility` can't be chosen now, if it can't. */
  function refusal(visibility: RecordPrivacy): PrivacyRefusal | undefined {
    const answer = source.answer();
    if (!answer || answer.visibility === visibility) return undefined;
    return visibility === 'private'
      ? answer.privateRefusal
      : answer.teamRefusal;
  }

  async function choose(visibility: RecordPrivacy) {
    const answer = source.answer();
    if (!answer || deps.commands.pending()) return;
    if (answer.visibility === visibility || refusal(visibility)) return;
    const result = await deps.commands.change(record(), visibility);
    if (result.ok) return;
    match(result.failure)
      .with({ kind: 'refused' }, ({ refusal }) =>
        deps.feedback.failure(privacyRefusalMessage(refusal))
      )
      .with({ kind: 'unavailable' }, () =>
        deps.feedback.failure(t('crmRecord.privacyUnavailable'))
      )
      .with({ kind: 'busy' }, () =>
        deps.feedback.failure(t('crmRecord.privacyBusy'))
      )
      .with({ kind: 'unchecked' }, () =>
        deps.feedback.failure(t('crmRecord.privacyUnchecked'))
      )
      // The record's view says it is gone once it reads again.
      .with({ kind: 'missing' }, () => undefined)
      .with({ kind: 'failed' }, () =>
        deps.feedback.failure(t('crmRecord.privacyFailed'))
      )
      .exhaustive();
  }

  return {
    record,
    open,
    setOpen,
    state,
    pending: deps.commands.pending,
    refusal,
    choose,
    retry: source.retry,
  };
}

export type RecordPrivacyController = ReturnType<
  typeof createRecordPrivacyControl
>;
