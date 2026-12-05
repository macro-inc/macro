import { deepEqual } from '@core/util/compareUtils';
import { Telemetry } from '@macro-inc/observability';
import { isTaskCreateId } from '@queries/task-create';
import type { QueryClient } from '@tanstack/solid-query';
import { createSignal, onCleanup } from 'solid-js';
import { taskSubmissionSchema } from './taskComposerDraftSchema';
import type { TaskComposerDraft } from './taskComposerStorage';

const PREFIX = 'task-composer-submission:';

export type TaskComposerSubmission = {
  id: string;
  userId: string;
  contextKey?: string;
  draft: Omit<TaskComposerDraft, 'timestamp'>;
  shareWithTeam: boolean;
};

function storageKey(userId: string, id: string) {
  return `${PREFIX}${encodeURIComponent(userId)}:${id}`;
}

export function taskSubmissionKey(userId: string, id?: string) {
  return id
    ? ['task-composer-submission', userId, id]
    : ['task-composer-submission', userId];
}

export function taskSubmissionDraftStorage(userId: string, id: string) {
  return {
    storageKey: `${storageKey(userId, id)}:editing`,
    expiryMs: null,
  };
}

export function loadTaskSubmissions(
  userId: string,
  contextKey?: string
): TaskComposerSubmission[] {
  const prefix = `${PREFIX}${encodeURIComponent(userId)}:`;
  const submissions: TaskComposerSubmission[] = [];
  try {
    for (let i = 0; i < localStorage.length; i++) {
      const key = localStorage.key(i);
      if (!key?.startsWith(prefix) || key.endsWith(':editing')) continue;
      try {
        const parsed = taskSubmissionSchema.safeParse(
          JSON.parse(localStorage.getItem(key) ?? 'null')
        );
        if (!parsed.success) continue;
        const value = parsed.data;
        if (
          value?.userId === userId &&
          value.contextKey === contextKey &&
          key === storageKey(userId, value.id)
        ) {
          submissions.push(value);
        }
      } catch {
        // A damaged entry must not hide other recoverable drafts.
      }
    }
  } catch (error) {
    console.warn('Failed to read pending task drafts:', error);
  }
  return submissions;
}

export function clearTaskSubmission(userId: string, id: string) {
  localStorage.removeItem(storageKey(userId, id));
  localStorage.removeItem(taskSubmissionDraftStorage(userId, id).storageKey);
}

/**
 * Move the recovery copy saved under `fromId`, an id the server refused
 * (`CONFLICT`): sending it again would be refused again. Its new key is local
 * only and never a task id, so the next send is a new create under a new id,
 * sharing only with a team the composer knows of. Returns the new key, or
 * `undefined` when nothing moved.
 */
export function moveTaskSubmission(
  userId: string,
  fromId: string
): string | undefined {
  const toId = crypto.randomUUID();
  try {
    const parsed = taskSubmissionSchema.safeParse(
      JSON.parse(localStorage.getItem(storageKey(userId, fromId)) ?? 'null')
    );
    if (!parsed.success) return undefined;
    // The edits go first: recovery lists only the record, so a write that
    // fails before the record lands leaves one draft, under the old key.
    const editing = localStorage.getItem(
      taskSubmissionDraftStorage(userId, fromId).storageKey
    );
    if (editing !== null)
      localStorage.setItem(
        taskSubmissionDraftStorage(userId, toId).storageKey,
        editing
      );
    localStorage.setItem(
      storageKey(userId, toId),
      JSON.stringify({ ...parsed.data, id: toId })
    );
  } catch (error) {
    console.warn('Failed to move a refused task draft:', error);
    try {
      clearTaskSubmission(userId, toId);
    } catch {
      // Storage is unavailable; nothing under the new key can be listed.
    }
    return undefined;
  }
  // The draft is under its new key now. Failing to clear the old one leaves
  // a second copy, which is refused again if sent; undoing the move here
  // could remove the only one.
  try {
    clearTaskSubmission(userId, fromId);
  } catch (error) {
    console.warn('Failed to clear a moved task draft:', error);
  }
  return toId;
}

/** Recovery lists exclude live attempts but retain durable input after an unconfirmed result. */
export function createTaskSubmissionList(
  client: QueryClient,
  userId: string,
  contextKey?: string
) {
  const cache = client.getMutationCache();
  const recoverable = () =>
    loadTaskSubmissions(userId, contextKey).filter(
      (submission) =>
        !cache.find({
          mutationKey: taskSubmissionKey(userId, submission.id),
          exact: true,
          // A mutation is added before execute marks it pending.
          predicate: ({ state }) =>
            state.status === 'idle' || state.status === 'pending',
        })
    );
  const [submissions, setSubmissions] = createSignal(recoverable());
  onCleanup(
    cache.subscribe(() => {
      setSubmissions(recoverable());
    })
  );
  return submissions;
}

/** Persist before starting the request, and retire only the confirmed submission. */
export async function submitTaskDraft<T extends { documentId: string }>(
  client: QueryClient,
  submission: TaskComposerSubmission,
  create: (confirm: (created: T) => void) => Promise<T | null>
): Promise<T | null> {
  const mutationKey = taskSubmissionKey(submission.userId, submission.id);
  if (client.isMutating({ mutationKey })) return null;
  return Telemetry.span('task.compose.submit', async (span) => {
    span.setAttr('task.draft_id', submission.id);
    // Do not send when this fails: closing the app would otherwise lose the input.
    const key = storageKey(submission.userId, submission.id);
    localStorage.setItem(key, JSON.stringify(submission));
    let confirmed: T | undefined;
    const confirm = (created: T) => {
      confirmed = created;
      span.setAttr('document.id', created.documentId);
      span.setAttr('task.creation_confirmed', true);
      try {
        clearTaskSubmission(submission.userId, submission.id);
      } catch (error) {
        console.warn('Failed to retire confirmed task draft:', error);
      }
    };
    return client
      .getMutationCache()
      .build(client, {
        mutationKey,
        retry: false,
        gcTime: 0,
        networkMode: 'always',
        mutationFn: async () => {
          try {
            const result = await span.span('task.compose.create', () =>
              create(confirm)
            );
            if (!result && !confirmed)
              span.error('Task creation was not confirmed');
            return confirmed ?? result;
          } catch (error) {
            // History or project checks cannot undo a confirmed creation.
            if (confirmed) return confirmed;
            throw error;
          }
        },
        onSuccess: (created) => {
          if (created && !confirmed) confirm(created);
        },
      })
      .execute(undefined);
  });
}

/**
 * Whether sending `current` repeats what `submission` last sent under its id,
 * so the create can reuse that id: the server returns the task the earlier
 * send made. A draft saved before ids were UUIDv7 never does.
 */
export function resendsSubmission(
  submission: TaskComposerSubmission,
  current: Pick<
    TaskComposerDraft,
    'title' | 'content' | 'propertyValues' | 'visiblePropertyIds'
  >,
  shareWithTeam: boolean
): boolean {
  return (
    isTaskCreateId(submission.id) &&
    current.title.trim() === submission.draft.title.trim() &&
    current.content.trim() === submission.draft.content.trim() &&
    deepEqual(current.propertyValues, submission.draft.propertyValues) &&
    // The fields shown are the ones the task pins.
    deepEqual(
      current.visiblePropertyIds,
      submission.draft.visiblePropertyIds
    ) &&
    shareWithTeam === submission.shareWithTeam
  );
}
