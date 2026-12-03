import { t } from '@app/lib/i18n';
import { Telemetry } from '@macro-inc/observability';
import { createSignal } from 'solid-js';
import { v7 as uuidv7 } from 'uuid';
import { KIND_LAYOUTS } from '../../passwords/core/kinds';
import { type PasswordDraft, validateDraft } from '../../passwords/core/types';
import type { AgentRequestsContext } from '../context/agent-requests-context';
import { type AgentRequestEvent, newItemDraft } from '../core/request';
import type { AnswerOutcome } from './request-card';

export type NewItemValidation = 'name' | 'url' | 'totp';

/**
 * A new vault item made to answer one request. The draft lives only here; it
 * goes to the vault's create route and nowhere else. Saving creates the item
 * once, however often it is retried, then answers the request with its id:
 * an answer that fails after the item exists retries only the answer, and
 * edits made after that go nowhere.
 */
export function createNewItem(
  context: Pick<AgentRequestsContext, 'createItem' | 'setTotp'>,
  request: AgentRequestEvent,
  answer: (itemId: string) => Promise<AnswerOutcome>
) {
  const [draft, setDraft] = createSignal<PasswordDraft>(
    newItemDraft(request.need, request.host, (field) =>
      t(`passwords.field_${field}`)
    )
  );
  const [totpKey, setTotpKey] = createSignal('');
  const [validation, setValidation] = createSignal<NewItemValidation>();
  const [failed, setFailed] = createSignal(false);
  const [busy, setBusy] = createSignal(false);
  // One item per sheet: the operation id makes a resent create return the
  // same item, and once it exists a retry only enrolls the seed and answers.
  const operationId = uuidv7();
  let created: { itemId: string; seeded: boolean } | undefined;

  function validate(): NewItemValidation | undefined {
    const invalid = validateDraft(draft());
    if (invalid) return invalid;
    const needsSeed =
      KIND_LAYOUTS[draft().kind].totp === 'required' && !totpKey().trim();
    return needsSeed ? 'totp' : undefined;
  }

  async function createItem(): Promise<string | undefined> {
    if (!created) {
      const result = await context.createItem(draft(), operationId);
      if (result.isErr()) return undefined;
      created = { itemId: result.value.id, seeded: false };
    }
    const seed = totpKey().trim();
    if (seed && !created.seeded) {
      if ((await context.setTotp(created.itemId, seed)).isErr())
        return undefined;
      created.seeded = true;
    }
    return created.itemId;
  }

  /** Save and answer; resolves to the answer's outcome, or undefined if saving failed. */
  async function save(): Promise<AnswerOutcome | undefined> {
    if (busy()) return undefined;
    const invalid = validate();
    setValidation(invalid);
    if (invalid) return undefined;
    setBusy(true);
    setFailed(false);
    const outcome = await Telemetry.span(
      'agent_requests.add_item',
      async (span) => {
        span.setAttr('agent_requests.request_id', request.requestId);
        span.setAttr('agent_requests.item_kind', draft().kind);
        const itemId = await span.run(createItem);
        if (!itemId) {
          span.setAttr('agent_requests.outcome', 'save_failed');
          return undefined;
        }
        span.setAttr('agent_requests.item_id', itemId);
        const answered = await span.run(() => answer(itemId));
        span.setAttr('agent_requests.outcome', answered);
        return answered;
      }
    );
    setBusy(false);
    if (!outcome) setFailed(true);
    return outcome;
  }

  return {
    draft,
    totpKey,
    validation,
    failed,
    busy,
    update(next: PasswordDraft) {
      setDraft(next);
      setValidation(undefined);
    },
    updateTotpKey(next: string) {
      setTotpKey(next);
      setValidation(undefined);
    },
    save,
  };
}

export type NewItem = ReturnType<typeof createNewItem>;
