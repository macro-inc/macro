import { createStore } from 'solid-js/store';
import type { MailboxRemovalSource } from '../context/crm-sources';
import {
  blockByDefault,
  type DeletedRecords,
  type DeletionDone,
  type DeletionPreview,
  type DeletionTarget,
  type RemovalRefusal,
} from '../core/mailbox-removal';

export type DeletionPromptPhase =
  | 'closed'
  | 'checking'
  | 'confirm'
  | 'deleting';

export type DeletionPromptState = {
  phase: DeletionPromptPhase;
  target: DeletionTarget | null;
  /** The counts the confirmation shows, which are what Delete deletes. */
  preview: DeletionPreview | null;
  /** Block mail from the preview's domains. */
  block: boolean;
  /** The counts changed since they were first shown. */
  changed: boolean;
  /**
   * A Delete with this request key went unanswered and may have gone through:
   * Delete again finishes it as it was sent, so the block choice holds until
   * new counts bring a new key.
   */
  unconfirmed: boolean;
  /** Why the last Delete was refused; the confirmation stays open. */
  refusal: RemovalRefusal | null;
};

export type DeletionPromptNotices = {
  deleted(done: DeletionDone): void;
  /**
   * Nothing was deleted and the prompt closed: counting failed, or the
   * records are gone or the caller may no longer delete them.
   */
  failed(refusal: RemovalRefusal): void;
};

export type DeletionPrompt = {
  state: DeletionPromptState;
  /** Counts what deleting the records takes, then asks. */
  offer(target: DeletionTarget): Promise<void>;
  setBlock(block: boolean): void;
  /** Deletes what was counted; true once the confirmation can close. */
  confirm(): Promise<boolean>;
  dismiss(): void;
};

/** Asking again can't help: the records are gone, or the caller can't delete them. */
const isGone = (refusal: RemovalRefusal) =>
  refusal === 'unavailable' ||
  refusal === 'permission' ||
  refusal === 'deletion_permission';

const CLOSED: DeletionPromptState = {
  phase: 'closed',
  target: null,
  preview: null,
  block: false,
  changed: false,
  unconfirmed: false,
  refusal: null,
};

/**
 * Asks before deleting companies and people, with what the deletion takes,
 * and deletes exactly what it counted: when the records changed before
 * Delete, the server refuses, and the prompt shows the new counts. One
 * request key covers every attempt at one set of counts, so a retried Delete
 * never deletes twice. Blocking mail starts on when mail sync added one of
 * the companies; once the person chooses, the choice stays.
 */
export function createDeletionPrompt(
  source: Pick<MailboxRemovalSource, 'previewDeletion' | 'deleteRecords'>,
  notices: DeletionPromptNotices
): DeletionPrompt {
  const [state, setState] = createStore<DeletionPromptState>({ ...CLOSED });
  let requestKey = '';
  let chosen = false;
  // A newer offer or a dismissal retires an older one still being counted.
  let generation = 0;

  const close = () => {
    generation += 1;
    setState({ ...CLOSED });
  };

  /** The preview to ask with, or the refusal that stops counting. */
  async function count(target: DeletionTarget) {
    const current = ++generation;
    const result = await source.previewDeletion(target.records);
    if (current !== generation) return undefined;
    return result;
  }

  return {
    state,
    async offer(target) {
      if (state.phase === 'deleting') return;
      chosen = false;
      setState({ ...CLOSED, phase: 'checking', target });
      const result = await count(target);
      if (!result) return;
      if (!result.ok) {
        close();
        notices.failed(result.refusal);
        return;
      }
      requestKey = crypto.randomUUID();
      setState({
        phase: 'confirm',
        preview: result.value,
        block: blockByDefault(result.value),
      });
    },
    setBlock(block) {
      if (state.phase !== 'confirm' || state.unconfirmed) return;
      chosen = true;
      setState('block', block);
    },
    async confirm() {
      const preview = state.preview;
      const target = state.target;
      if (state.phase !== 'confirm' || !preview || !target) return false;
      setState({ phase: 'deleting', refusal: null });
      const result = await source.deleteRecords({
        preview,
        blockDomains: state.block && preview.domains.length > 0,
        requestKey,
      });
      if (result.ok) {
        close();
        notices.deleted(result.value);
        return true;
      }
      if (result.refusal === 'unconfirmed') {
        setState({ phase: 'confirm', unconfirmed: true });
        return false;
      }
      const gone = (refusal: RemovalRefusal) => {
        close();
        notices.failed(refusal);
        return true;
      };
      if (isGone(result.refusal)) return gone(result.refusal);
      if (result.refusal !== 'stale') {
        setState({ phase: 'confirm', refusal: result.refusal });
        return false;
      }
      const recount = await count(target);
      if (!recount) return true;
      if (!recount.ok) {
        if (isGone(recount.refusal)) return gone(recount.refusal);
        setState({ phase: 'confirm', refusal: recount.refusal });
        return false;
      }
      requestKey = crypto.randomUUID();
      setState({
        phase: 'confirm',
        preview: recount.value,
        block: chosen ? state.block : blockByDefault(recount.value),
        changed: true,
        unconfirmed: false,
      });
      return false;
    },
    dismiss() {
      if (state.phase === 'deleting') return;
      close();
    },
  };
}

export async function leaveDeletion(
  done: DeletionDone,
  leave: (deleted: DeletedRecords) => Promise<void>
) {
  try {
    await leave(done.deleted);
  } finally {
    done.refresh();
  }
}
