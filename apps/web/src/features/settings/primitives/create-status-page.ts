import { t } from '@app/lib/i18n';
import { createMemo, createSignal, onCleanup } from 'solid-js';
import type { StatusCardState } from './create-status-card';

/** The page's cards: which have changes, and saving or discarding them all. */
export function createStatusPage() {
  const [cards, setCards] = createSignal<readonly StatusCardState[]>([]);
  const register = (card: StatusCardState) => {
    setCards((current) => [...current, card]);
    return () => setCards((current) => current.filter((c) => c !== card));
  };
  const dirty = createMemo(() => cards().filter((card) => card.dirty()));
  const pending = () => cards().some((card) => card.saving());
  /** Some changed card has a draft the server would refuse, such as a blank name. */
  const invalid = () => dirty().some((card) => !card.valid());

  /**
   * Save every changed card, one catalog after another: each catalog saves
   * on its own, so a failure leaves the cards before it saved.
   */
  const save = async () => {
    for (const card of dirty()) await card.save();
  };
  const cancel = () => {
    if (pending()) return;
    for (const card of cards()) card.cancel();
  };
  const error = () =>
    dirty()
      .map((card) => card.saveError())
      .find((message) => message !== undefined);

  return { register, dirty, pending, invalid, save, cancel, error };
}

type LeaveRequest = {
  promise: Promise<boolean>;
  resolve: (allow: boolean) => void;
  cleanup: () => void;
  signal?: AbortSignal;
};

/**
 * Leaving with unsaved changes asks Keep editing, Discard or Save. A request
 * resolves true once the drafts are discarded or saved, false when the user
 * keeps editing or a newer navigation supersedes it.
 */
export function createStatusPageLeave(
  page: ReturnType<typeof createStatusPage>
) {
  const [open, setOpen] = createSignal(false);
  const [saving, setSaving] = createSignal(false);
  const [error, setError] = createSignal<string>();
  let disposed = false;
  let pending: LeaveRequest | undefined;
  const busy = () => saving() || page.pending();

  const finish = (allow: boolean) => {
    const request = pending;
    pending = undefined;
    setOpen(false);
    setError(undefined);
    request?.cleanup();
    request?.resolve(allow);
  };

  const requestLeave = (signal?: AbortSignal): boolean | Promise<boolean> => {
    if (disposed || signal?.aborted) return false;
    // A router navigation supersedes a sheet decision, and vice versa.
    if (pending && pending.signal !== signal) finish(false);
    if (page.dirty().length === 0) return true;
    if (busy()) return false;
    if (pending) return pending.promise;

    let resolve!: (allow: boolean) => void;
    const promise = new Promise<boolean>((done) => {
      resolve = done;
    });
    const abort = () => finish(false);
    pending = {
      promise,
      resolve,
      signal,
      cleanup: () => signal?.removeEventListener('abort', abort),
    };
    signal?.addEventListener('abort', abort, { once: true });
    setError(undefined);
    setOpen(true);
    return promise;
  };

  const keepEditing = () => {
    if (!saving()) finish(false);
  };

  const discard = () => {
    if (!pending || busy()) return;
    page.cancel();
    finish(true);
  };

  /** Save from the dialog: it stays open with the error when a save fails. */
  const save = async (persist: () => Promise<void>) => {
    const request = pending;
    if (!request || busy()) return;
    setError(undefined);
    if (page.invalid()) {
      setError(t('settingsTasks.invalid'));
      return;
    }
    setSaving(true);
    try {
      await persist();
    } finally {
      // Cleared even when a newer navigation took over this request, or the
      // dialog would stay busy and refuse every later leave.
      setSaving(false);
    }
    if (disposed || pending !== request) return;
    if (page.dirty().length === 0) finish(true);
    else setError(page.error() ?? t('settingsTasks.statusSaveFailed'));
  };

  onCleanup(() => {
    disposed = true;
    finish(false);
  });

  return { open, saving, error, requestLeave, keepEditing, discard, save };
}
