import type { MachineDef, Transition } from '@macro-inc/machine';
import { match } from 'ts-pattern';

/**
 * Drive's inline name field (`InlineNameInput`) as a state machine.
 *
 * Pure: no DOM, no timers. The component runs the settling window, focus,
 * and the write; this module decides what Enter, Escape, blur and a write's
 * end mean in each state.
 *
 * Lifecycle:  settling → editing → committing → editing (failed) | closed
 *
 * While `settling`, just after the field mounts, a menu that closed to open
 * it can still take focus back, so a blur takes focus back again instead of
 * committing. A field `committing` or `closed` ignores Enter, Escape and
 * blur. The typed text is the component's, not a state's: it changes on
 * every key, and the settling state owns a live scope.
 */

export type InlineNameFieldState =
  | { readonly t: 'settling' }
  | { readonly t: 'editing' }
  | { readonly t: 'committing' }
  | { readonly t: 'closed' };

/** What the field holds when Enter or blur commits it. */
type Submission = {
  /** The typed name, trimmed. */
  readonly name: string;
  /** The owner holds the field (a write elsewhere is in flight). */
  readonly disabled: boolean;
};

export type InlineNameFieldEvent =
  /** The settling window passed. */
  | { readonly t: 'settled' }
  | ({ readonly t: 'enter' } & Submission)
  | ({ readonly t: 'blur' } & Submission)
  | { readonly t: 'escape' }
  /** The owner's write ended, saved or not, with the field still mounted. */
  | { readonly t: 'write-settled' };

export type InlineNameFieldCommand =
  /** Focus the field and select the name's stem. */
  | { readonly t: 'select-name' }
  /** Give the field the keyboard back, keeping the caret where it was. */
  | { readonly t: 'focus' }
  | { readonly t: 'write'; readonly name: string }
  | { readonly t: 'cancel' };

type Result =
  | Transition<InlineNameFieldState, InlineNameFieldCommand>
  | undefined;

export const INLINE_NAME_FIELD_INITIAL: InlineNameFieldState = {
  t: 'settling',
};

const CLOSE: Result = { state: { t: 'closed' }, commands: [{ t: 'cancel' }] };

/** An empty name cancels; a held field ignores the commit. */
function submit(e: Submission): Result {
  if (e.disabled) return undefined;
  if (!e.name) return CLOSE;
  return {
    state: { t: 'committing' },
    commands: [{ t: 'write', name: e.name }],
  };
}

export const inlineNameFieldDef: MachineDef<
  InlineNameFieldState,
  InlineNameFieldEvent,
  InlineNameFieldCommand
> = {
  settling: {
    on: (s, e) =>
      match(e)
        .with({ t: 'settled' }, () => ({ state: { t: 'editing' as const } }))
        .with({ t: 'enter' }, submit)
        // A fresh settling window, in case the menu takes focus again.
        .with({ t: 'blur' }, () => ({
          state: s,
          commands: [{ t: 'select-name' as const }],
        }))
        .with({ t: 'escape' }, () => CLOSE)
        .with({ t: 'write-settled' }, () => undefined)
        .exhaustive(),
  },
  editing: {
    on: (_s, e) =>
      match(e)
        .with({ t: 'enter' }, { t: 'blur' }, submit)
        .with({ t: 'escape' }, () => CLOSE)
        .with({ t: 'settled' }, { t: 'write-settled' }, () => undefined)
        .exhaustive(),
  },
  committing: {
    on: (_s, e) =>
      match(e)
        // A write that ends with the field still open failed, or its owner
        // kept the field: Enter retries, Escape cancels, blur commits again.
        .with({ t: 'write-settled' }, () => ({
          state: { t: 'editing' as const },
          commands: [{ t: 'focus' as const }],
        }))
        .with(
          { t: 'settled' },
          { t: 'enter' },
          { t: 'blur' },
          { t: 'escape' },
          () => undefined
        )
        .exhaustive(),
  },
  closed: { on: () => undefined },
};
