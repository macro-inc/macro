import type { RoutineEntity } from '@entity/types/entity';
import type { Accessor } from 'solid-js';
import type { RunChain } from '../core/cascade';
import type { CodeReview } from '../core/code-review';
import type { ScheduleDraft } from '../core/draft';
import type { HistoryRecord } from '../core/history';
import type { UnusableItem } from '../core/knobs';
import type { RoutineSnapshot } from '../core/routine';

export type RoutineDetailSource = {
  routine: Accessor<RoutineSnapshot | undefined>;
  entity: Accessor<RoutineEntity | undefined>;
  loading: Accessor<boolean>;
  error: Accessor<boolean>;
  /**
   * The server won't read this routine to the viewer, which it does only for
   * its owner: it is someone else's routine (or gone).
   */
  readRefused: Accessor<boolean>;
  update(draft: ScheduleDraft): Promise<RoutineSnapshot>;
  run(): void;
  runPending: Accessor<boolean>;
  setEnabled(enabled: boolean): void;
  activationPending: Accessor<boolean>;
  duplicate(): void;
  duplicationPending: Accessor<boolean>;
  history: Accessor<HistoryRecord[]>;
  historyLoading: Accessor<boolean>;
  historyError: Accessor<boolean>;
  refreshHistory(): Promise<unknown>;
  /**
   * One of the viewer's routines' names, by id, from what the page has read;
   * undefined for another person's routine or one that's gone.
   */
  routineName(id: string): string | undefined;
  /** The chain of routines of one of this routine's runs, by the run's id. */
  createRunChain(
    runId: Accessor<string | undefined>
  ): Accessor<RunChain | undefined>;
  /** The routine is paused until its owner reviews its code for a new SDK. */
  codeReview: Accessor<CodeReview | undefined>;
  /** Save the proposed code update and resume the routine. */
  approveCodeUpdate(): Promise<void>;
  codeUpdatePending: Accessor<boolean>;
  /**
   * Picked items its owner can't use now, as the scheduler checked them;
   * their knobs need a new pick. Empty for anyone but its owner.
   */
  unusableItems: Accessor<readonly UnusableItem[]>;
  /** The routines this routine's runs created, finished ones included. */
  subRoutines: Accessor<readonly RoutineSnapshot[]>;
  /** The routine whose run created this one, when it is still there. */
  parent: Accessor<{ id: string; name: string } | undefined>;
  /** Make this sub-routine the owner's own: it stops following its parent. */
  keepAsOwn(): void;
  keepAsOwnPending: Accessor<boolean>;
};
export type RoutineCreatorSource = {
  pending: Accessor<boolean>;
  create(draft: ScheduleDraft): Promise<string>;
};
export type RoutineDraftStorage = {
  load(): ScheduleDraft | null;
  save(draft: ScheduleDraft): void;
  clear(): void;
};
export type RoutineListSource = {
  routines: Accessor<readonly RoutineSnapshot[]>;
  /** Every routine another routine's run created, to nest under it. */
  subRoutines: Accessor<readonly RoutineSnapshot[]>;
  loading: Accessor<boolean>;
  error: Accessor<boolean>;
  refresh(): Promise<unknown>;
  setEnabled(id: string, enabled: boolean): void;
  pendingId: Accessor<string | undefined>;
};
/** What a routine row's menu does to the routine, by id. */
export type RoutineRowOperations = {
  /** The routine as an entity, for links, sharing and delete. */
  entity(id: string): RoutineEntity | undefined;
  run(id: string): void;
  /** Its "Run now" was chosen and the server hasn't answered yet. */
  runPending(id: string): boolean;
  /** Stop its run in progress. */
  stop(id: string): void;
  /** Its Stop was chosen and the server hasn't answered yet. */
  stopPending(id: string): boolean;
  duplicate(id: string): void;
  /** Make a sub-routine the owner's own: it stops following its parent. */
  keepAsOwn(id: string): void;
  /**
   * How many routines its runs created, as its page lists them (finished
   * one-time ones too, up to the server's cap): deleting it deletes them.
   * Undefined when they couldn't be read.
   */
  createdCount(id: string): Promise<number | undefined>;
};
