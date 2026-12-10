import { type Accessor, createSignal } from 'solid-js';
import { createStore } from 'solid-js/store';
import type { MailboxRemovalSource } from '../context/crm-sources';
import type {
  RemovalDone,
  RemovalPreview,
  RemovalRefusal,
  RestoreDone,
  TrashRecord,
} from '../core/mailbox-removal';

export type RemovalPromptPhase = 'closed' | 'checking' | 'confirm' | 'removing';

export type RemovalPromptState = {
  phase: RemovalPromptPhase;
  /** The mailbox being counted, asked about or removed. */
  linkId: string | null;
  /** The counts the confirmation shows, which are what Remove removes. */
  preview: RemovalPreview | null;
  /** The counts changed since they were first shown. */
  changed: boolean;
  /** The last Remove went unanswered: Remove again finishes it, once. */
  unconfirmed: boolean;
};

export type RemovalPromptNotices = {
  removed(done: RemovalDone): void;
  /** The mailbox added nothing that only it holds. */
  nothing(): void;
  failed(refusal: RemovalRefusal, during: 'count' | 'remove'): void;
};

export type RemovalPrompt = {
  state: RemovalPromptState;
  /** Counts what only the mailbox added and asks, unless it added nothing. */
  offer(linkId: string): Promise<void>;
  confirm(): Promise<void>;
  dismiss(): void;
};

const CLOSED: RemovalPromptState = {
  phase: 'closed',
  linkId: null,
  preview: null,
  changed: false,
  unconfirmed: false,
};

const isEmpty = (preview: RemovalPreview) =>
  preview.companies === 0 && preview.contacts === 0;

/**
 * Asks to remove what only one mailbox added, and removes exactly what it
 * counted: when the records changed before Remove, the server refuses, and
 * the prompt asks again with the new counts. One request key covers every
 * attempt at one set of counts, so a retried Remove never removes twice.
 */
export function createRemovalPrompt(
  source: Pick<MailboxRemovalSource, 'preview' | 'remove'>,
  notices: RemovalPromptNotices
): RemovalPrompt {
  const [state, setState] = createStore<RemovalPromptState>({ ...CLOSED });
  let requestKey = '';
  // A newer offer or a dismissal retires an older one still being counted.
  let generation = 0;

  const ask = (preview: RemovalPreview, changed: boolean) => {
    requestKey = crypto.randomUUID();
    setState({ phase: 'confirm', preview, changed, unconfirmed: false });
  };

  const close = () => {
    generation += 1;
    setState({ ...CLOSED });
  };

  async function count(linkId: string, changed: boolean) {
    const current = ++generation;
    const result = await source.preview(linkId);
    if (current !== generation) return;
    if (!result.ok) {
      close();
      notices.failed(result.refusal, 'count');
      return;
    }
    if (isEmpty(result.value)) {
      close();
      notices.nothing();
      return;
    }
    ask(result.value, changed);
  }

  return {
    state,
    async offer(linkId) {
      if (state.phase === 'removing') return;
      setState({ ...CLOSED, phase: 'checking', linkId });
      await count(linkId, false);
    },
    async confirm() {
      const preview = state.preview;
      if (state.phase !== 'confirm' || !preview) return;
      setState('phase', 'removing');
      const result = await source.remove({ preview, requestKey });
      if (result.ok) {
        close();
        notices.removed(result.value);
        return;
      }
      if (result.refusal === 'unconfirmed') {
        setState({ phase: 'confirm', unconfirmed: true });
        return;
      }
      if (result.refusal === 'stale') {
        setState('phase', 'removing');
        await count(preview.mailbox.linkId, true);
        return;
      }
      close();
      notices.failed(result.refusal, 'remove');
    },
    dismiss() {
      if (state.phase === 'removing') return;
      close();
    },
  };
}

export type TrashRestoreNotices = {
  restored(done: RestoreDone): void;
  failed(refusal: RemovalRefusal): void;
};

export type TrashRestore = {
  /** The removal a restore is running for, which holds its other restores. */
  busy: Accessor<string | undefined>;
  /** Resolves with what the server restored, or undefined when it refused. */
  restore(input: {
    removalId: string;
    records?: TrashRecord[];
  }): Promise<RestoreDone | undefined>;
};

/** Restores from the Trash one request at a time, and says what came back. */
export function createTrashRestore(
  source: Pick<MailboxRemovalSource, 'restore'>,
  notices: TrashRestoreNotices
): TrashRestore {
  const [busy, setBusy] = createSignal<string>();
  return {
    busy,
    async restore(input) {
      if (busy()) return undefined;
      setBusy(input.removalId);
      const result = await source.restore(input);
      setBusy(undefined);
      if (!result.ok) {
        notices.failed(result.refusal);
        return undefined;
      }
      notices.restored(result.value);
      return result.value;
    },
  };
}
