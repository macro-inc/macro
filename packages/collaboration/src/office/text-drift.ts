import { type DeltaOp, transform } from './rich-text-delta';

/** Text changes per shared text (a paragraph, a text body), in order. */
export type TextChanges = Map<string, DeltaOp[][]>;

/**
 * Keeps an editing engine's copy of shared rich texts in step with the
 * shared document while both change.
 *
 * Changes from other peers reach the engine as whole texts, together with
 * the deltas that took its copy there (its "drift"), so carets follow them
 * exactly instead of being guessed from the texts. A local edit runs in the
 * engine against the text it knows; changes that arrive meanwhile are held
 * as in flight, the edit's own deltas are rebased past them before they are
 * written, and they become drift past the edit, so both sides converge.
 */
export class TextDrift {
  /** Remote text changes seen while a local edit is in flight. */
  private inflight: TextChanges | null = null;
  /**
   * Per text, the changes that take the engine's copy to the shared one
   * (in the engine's coordinates).
   */
  private drift: TextChanges = new Map();

  /** Notes text changes from elsewhere. */
  remote(changes: TextChanges) {
    if (this.inflight) {
      // Where these land relative to the engine's copy is known once the
      // local edit is done (see `finish`).
      for (const [id, list] of changes)
        this.inflight.set(id, [...(this.inflight.get(id) ?? []), ...list]);
    } else {
      for (const [id, list] of changes)
        for (const delta of list) this.add(id, delta);
    }
  }

  /** A local edit starts in the engine. */
  begin() {
    this.inflight = new Map();
  }

  /**
   * The local edit failed: the engine's copy is as it was, so the changes
   * seen meanwhile apply to it as made.
   */
  abort() {
    for (const [id, list] of this.inflight ?? [])
      for (const delta of list) this.add(id, delta);
    this.inflight = null;
  }

  /** The local edit is done: the remote changes seen while it ran. */
  finish(): TextChanges {
    const seen = this.inflight ?? new Map();
    this.inflight = null;
    return seen;
  }

  /**
   * A local delta rebased past the remote changes to its text seen while it
   * was made. Where both inserted at one spot this person's text goes first,
   * right after what they typed before, so each person's typing stays in
   * one piece.
   */
  static rebase(
    delta: DeltaOp[],
    remote: readonly DeltaOp[][] | undefined
  ): DeltaOp[] {
    if (!remote?.length) return delta;
    return remote.reduce((l, r) => transform(r, l, true), delta);
  }

  /**
   * Records, as drift, the remote changes made during a local edit as the
   * engine (which has the local edit) must apply them: past the local
   * change, and after it where both inserted at one spot, as the shared text
   * has them.
   */
  settle(seen: TextChanges, local: ReadonlyMap<string, DeltaOp[]>) {
    for (const [id, remote] of seen) {
      let mine = local.get(id) ?? [];
      for (const r of remote) {
        this.add(id, transform(mine, r));
        mine = transform(r, mine, true);
      }
    }
  }

  /** Takes the drift recorded so far, to hand to the engine. */
  take(): TextChanges {
    const drift = this.drift;
    this.drift = new Map();
    return drift;
  }

  private add(id: string, delta: DeltaOp[]) {
    const list = this.drift.get(id) ?? [];
    list.push(delta);
    this.drift.set(id, list);
  }
}
