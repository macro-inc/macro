import { createWritableMemo } from '@solid-primitives/memo';
import { type Accessor, createMemo, on } from 'solid-js';

/**
 * A record list's Visible/Archived choice. It holds while the user, their
 * admin role and the record stay the same, and goes back to Visible when one
 * of them changes; an edit to the record, archiving it included, keeps it.
 */
export function createArchivedChoice(sources: {
  userId: Accessor<string | undefined>;
  isAdmin: Accessor<boolean>;
  record: Accessor<{ id: string; teamId?: string } | undefined>;
}) {
  // `on` runs whenever a source notifies, even with an equal value; memos
  // notify only when the value changes.
  const userId = createMemo(sources.userId);
  const isAdmin = createMemo(sources.isAdmin);
  const teamId = createMemo(() => sources.record()?.teamId);
  const recordId = createMemo(() => sources.record()?.id);
  const [archivedRecord, setArchivedRecord] = createWritableMemo(
    on([userId, isAdmin, teamId, recordId], (): string | undefined => undefined)
  );
  const archived = () =>
    isAdmin() && !!recordId() && archivedRecord() === recordId();
  const setArchived = (value: boolean) =>
    setArchivedRecord(value ? recordId() : undefined);
  return [archived, setArchived] as const;
}
