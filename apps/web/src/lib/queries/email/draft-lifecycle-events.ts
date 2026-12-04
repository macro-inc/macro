import { createCrossTabBus } from '@core/cross-tab/cross-tab-bus';

export type DraftLifecycleChange = {
  draftId: string;
  inboxId?: string;
  changedAt: number;
  /** The draft was deleted. */
  deleted?: boolean;
  /** A delete that waits behind an earlier write: the server doesn't have it yet. */
  queued?: boolean;
  /** The draft went out as a sent message. */
  sent?: boolean;
  restoration?: {
    originalDraftId: string;
    threadId: string;
    replyingToId?: string | null;
    includeSignature?: boolean | null;
  };
};

const lifecycleBus = createCrossTabBus<DraftLifecycleChange>({
  channelName: 'macro-email-draft-lifecycle',
  storageKey: 'macro:email-draft-lifecycle',
  parse(value) {
    if (typeof value !== 'object' || value === null) return null;
    const candidate = value as Partial<DraftLifecycleChange>;
    if (
      typeof candidate.draftId !== 'string' ||
      typeof candidate.changedAt !== 'number' ||
      (candidate.inboxId !== undefined &&
        typeof candidate.inboxId !== 'string') ||
      (candidate.deleted !== undefined &&
        typeof candidate.deleted !== 'boolean') ||
      (candidate.queued !== undefined &&
        typeof candidate.queued !== 'boolean') ||
      (candidate.sent !== undefined && typeof candidate.sent !== 'boolean')
    ) {
      return null;
    }
    const restoration = candidate.restoration;
    if (
      restoration !== undefined &&
      (typeof restoration !== 'object' ||
        restoration === null ||
        typeof restoration.originalDraftId !== 'string' ||
        typeof restoration.threadId !== 'string' ||
        (restoration.replyingToId != null &&
          typeof restoration.replyingToId !== 'string') ||
        (restoration.includeSignature != null &&
          typeof restoration.includeSignature !== 'boolean'))
    )
      return null;
    return candidate as DraftLifecycleChange;
  },
  getMessageKey: (message) =>
    `${message.draftId}:${message.inboxId ?? ''}:${message.changedAt}:${message.restoration ? 'restored' : message.sent ? 'sent' : message.deleted ? 'deleted' : 'changed'}`,
});

export function publishDraftLifecycleChange(
  draftId: string,
  inboxId?: string
): void {
  lifecycleBus.publish({ draftId, inboxId, changedAt: Date.now() });
}

export function publishDraftDeleted(
  draftId: string,
  inboxId?: string,
  options: { queued?: boolean } = {}
): void {
  lifecycleBus.publish({
    draftId,
    inboxId,
    deleted: true,
    changedAt: Date.now(),
    ...(options.queued && { queued: true }),
  });
}

/** Published once the provider delivered the draft. */
export function publishDraftSent(draftId: string, inboxId?: string): void {
  lifecycleBus.publish({ draftId, inboxId, sent: true, changedAt: Date.now() });
}

/** Only identity is broadcast; mounted editors reread the restored durable draft. */
export function publishDraftRestoration(
  change: Omit<DraftLifecycleChange, 'changedAt'> & {
    restoration: NonNullable<DraftLifecycleChange['restoration']>;
  }
): void {
  lifecycleBus.publish({ ...change, changedAt: Date.now() });
}

export function subscribeToDraftLifecycleChanges(
  listener: (change: DraftLifecycleChange) => void
): VoidFunction {
  return lifecycleBus.subscribe(listener);
}
