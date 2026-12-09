import {
  MAX_PEOPLE_BATCH,
  type PeopleScope,
} from '@graphql-cache/people/generated';
import type { PeopleCache } from '@graphql-cache/people/host';
import { PEOPLE_UNSUPPORTED } from '@graphql-cache/people/protocol';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { type Span, Telemetry } from '@macro-inc/observability';
import {
  EMPTY_PERSON_FACTS,
  equalPersonFacts,
  type PersonFactPatch,
  type PersonFacts,
  stripPolicy9PersonFacts,
} from './context-facts';
import {
  knownPeoplePolicy,
  probePeoplePolicy,
  UNIFIED_PEOPLE_POLICY_VERSION,
} from './host-policy';

export class ContactContextCanceled extends Error {
  constructor() {
    super('Contact context publication canceled');
  }
}
export type ContactContextPublishState =
  | 'waiting'
  | 'publishing'
  | 'ready'
  | 'unsupported';

/** One serial publisher. At most 500 dirty IDs and one 500-row write; overflow
 * replaces the snapshot instead of retaining an unbounded update history.
 * Source snapshots contain existing channel/inbox facts, never directory rows. */
export class ContactContextPublisher {
  private readonly generation = cacheSessionGeneration.capture();
  private source: ReadonlyMap<string, PersonFacts> | undefined;
  private readonly dirty = new Map<string, number>();
  private sequence = 0;
  private continuity = 0;
  private full = true;
  private epoch: string | undefined;
  private stopped = false;
  private unsupported = false;
  private pendingPolicy9FactsRepair = false;
  private running: Promise<ContactContextPublishState> | undefined;

  constructor(
    private readonly cache: Pick<PeopleCache, 'context' | 'update'> &
      Partial<Pick<PeopleCache, 'search'>>,
    private readonly scope: PeopleScope,
    private readonly current: () => boolean
  ) {}

  private supportsPolicy9Facts(): boolean {
    return (
      (knownPeoplePolicy(this.cache) ?? 0) >= UNIFIED_PEOPLE_POLICY_VERSION
    );
  }

  private wireFacts(facts: PersonFacts): PersonFacts {
    return this.supportsPolicy9Facts() ? facts : stripPolicy9PersonFacts(facts);
  }

  private hasOmittedPolicy9Facts(raw: PersonFacts, wire: PersonFacts): boolean {
    return (
      (raw.macroFrecencyMs != null && wire.macroFrecencyMs === undefined) ||
      (raw.emailFrecencyMs != null && wire.emailFrecencyMs === undefined)
    );
  }

  private markDirty(id: string): void {
    if (this.full) return;
    if (!this.dirty.has(id) && this.dirty.size === MAX_PEOPLE_BATCH) {
      this.full = true;
      this.dirty.clear();
    } else this.dirty.set(id, ++this.sequence);
  }

  get pendingCount(): number {
    return this.dirty.size;
  }

  get needsPolicyRepair(): boolean {
    return this.pendingPolicy9FactsRepair;
  }

  replace(source: ReadonlyMap<string, PersonFacts> | undefined): void {
    if (this.stopped || this.unsupported || source === this.source) return;
    const previous = this.source;
    this.source = source;
    if (!source || !previous) {
      this.continuity++;
      this.full = true;
      this.pendingPolicy9FactsRepair = false;
      this.dirty.clear();
      return;
    }
    if (this.full) return;
    const same = (a: PersonFacts | undefined, b: PersonFacts | undefined) => {
      if (knownPeoplePolicy(this.cache) === undefined)
        return equalPersonFacts(a, b);
      return equalPersonFacts(
        a ? this.wireFacts(a) : undefined,
        b ? this.wireFacts(b) : undefined
      );
    };
    for (const [id, facts] of source)
      if (!same(facts, previous.get(id))) this.markDirty(id);
    for (const id of previous.keys()) if (!source.has(id)) this.markDirty(id);
  }

  dispose(): void {
    this.stopped = true;
    this.source = undefined;
    this.pendingPolicy9FactsRepair = false;
    this.dirty.clear();
  }

  flush(): Promise<ContactContextPublishState> {
    if (this.running) return this.running;
    if (this.unsupported) return Promise.resolve('unsupported');
    if (this.stopped || !this.source) return Promise.resolve('waiting');
    this.running = this.publish();
    return this.running;
  }

  private assertActive(continuity: number): void {
    if (
      this.stopped ||
      !this.source ||
      continuity !== this.continuity ||
      !cacheSessionGeneration.isCurrent(this.generation) ||
      !this.current()
    )
      throw new ContactContextCanceled();
  }

  private async write(
    action: Parameters<PeopleCache['update']>[0]['action'],
    epoch: string,
    continuity: number,
    span: Span
  ): Promise<void> {
    this.assertActive(continuity);
    await span.run(() =>
      this.cache.update({ scope: this.scope, epoch, action }, this.generation)
    );
    this.assertActive(continuity);
  }

  private async patchDirty(
    epoch: string,
    continuity: number,
    span: Span
  ): Promise<void> {
    while (!this.full && this.dirty.size) {
      this.assertActive(continuity);
      const batch = [...this.dirty]; // capped before admission, not after copying
      const updates = batch.map(([userId]) => {
        const raw = this.source?.get(userId) ?? EMPTY_PERSON_FACTS;
        const facts = this.wireFacts(raw);
        if (this.hasOmittedPolicy9Facts(raw, facts))
          this.pendingPolicy9FactsRepair = true;
        return { userId, facts };
      });
      await this.write({ kind: 'patch', updates }, epoch, continuity, span);
      // A later change to this same ID survives the earlier write's ack.
      for (const [id, sequence] of batch)
        if (this.dirty.get(id) === sequence) this.dirty.delete(id);
    }
  }

  private async repairOmittedPolicy9Facts(
    continuity: number,
    probedThisFlush: boolean
  ): Promise<boolean> {
    if (!this.pendingPolicy9FactsRepair) return probedThisFlush;
    let probed = probedThisFlush;
    if (
      knownPeoplePolicy(this.cache) === undefined &&
      !probed &&
      this.cache.search
    ) {
      probed = true;
      await probePeoplePolicy(this.cache, this.scope);
      this.assertActive(continuity);
    }
    const policy = knownPeoplePolicy(this.cache);
    if (policy === undefined) return probed;
    this.pendingPolicy9FactsRepair = false;
    if (policy >= UNIFIED_PEOPLE_POLICY_VERSION && this.source) {
      for (const [id, facts] of this.source) {
        if (facts.macroFrecencyMs != null || facts.emailFrecencyMs != null)
          this.markDirty(id);
      }
    }
    return probed;
  }

  private async snapshot(continuity: number, span: Span): Promise<void> {
    this.assertActive(continuity);
    const source = this.source;
    if (!source) return;
    this.full = false;
    this.pendingPolicy9FactsRepair = false;
    this.dirty.clear(); // this snapshot covers all currently queued source values
    const state = await span.run(() => this.cache.context(this.scope));
    this.assertActive(continuity);
    if (state.kind === 'unsupported') {
      this.unsupported = true;
      this.source = undefined;
      return;
    }
    const epoch = crypto.randomUUID();
    span.setAttr('contacts.context_epoch', epoch);
    span.setAttr('contacts.context_rows', source.size);
    await this.write(
      {
        kind: 'begin',
        previousEpoch: state.kind === 'missing' ? null : state.epoch,
      },
      epoch,
      continuity,
      span
    );
    let updates: PersonFactPatch[] = [];
    for (const [userId, facts] of source) {
      if (this.full) return; // overflow supersedes the incomplete snapshot
      const wire = this.wireFacts(facts);
      if (this.hasOmittedPolicy9Facts(facts, wire))
        this.pendingPolicy9FactsRepair = true;
      updates.push({ userId, facts: wire });
      if (updates.length === MAX_PEOPLE_BATCH) {
        await this.write({ kind: 'patch', updates }, epoch, continuity, span);
        updates = [];
      }
    }
    if (updates.length)
      await this.write({ kind: 'patch', updates }, epoch, continuity, span);
    await this.patchDirty(epoch, continuity, span);
    if (this.full) return;
    await this.write({ kind: 'commit' }, epoch, continuity, span);
    this.epoch = epoch;
  }

  private async publish(): Promise<ContactContextPublishState> {
    const continuity = this.continuity;
    try {
      return await Telemetry.span('contacts.context.publish', async (span) => {
        span.setAttr('cache.storage_generation', this.scope.storageGeneration);
        try {
          let probed = false;
          do {
            this.assertActive(continuity);
            if (this.full || !this.epoch) await this.snapshot(continuity, span);
            else await this.patchDirty(this.epoch, continuity, span);
            if (this.unsupported) return 'unsupported';
            probed = await this.repairOmittedPolicy9Facts(continuity, probed);
          } while (this.full || this.dirty.size);
          return 'ready';
        } catch (error) {
          if (!(error instanceof ContactContextCanceled))
            span.error('Contact context publication failed');
          throw error;
        }
      });
    } catch (error) {
      // A rejected call may already have committed. Never replay its epoch:
      // the next attempt reads publication state and begins a new snapshot.
      this.full = true;
      this.epoch = undefined;
      if (error instanceof Error && error.message === PEOPLE_UNSUPPORTED) {
        this.unsupported = true;
        this.source = undefined;
        this.dirty.clear();
        return 'unsupported';
      }
      throw error;
    } finally {
      this.running = undefined;
    }
  }
}
