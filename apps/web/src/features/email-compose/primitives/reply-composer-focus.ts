import { makeEventListener } from '@solid-primitives/event-listener';
import { type Accessor, onCleanup, onMount } from 'solid-js';

/**
 * Whether a reply composer takes the keyboard when it mounts. A saved reply
 * that reappears with its thread (opening it, stepping to it with j/k, the
 * reading pane following the list cursor) waits on desktop until it is
 * clicked or replied to: taking the keyboard would type the next j into it.
 */
export function takesFocusOnMount(mount: {
  /** Mounted from a saved reply draft. */
  savedReply: boolean;
  /** A reply key, button or hand-off asked for this reply. */
  requested: boolean;
  /** Restores a send the user just undid. */
  restoredSend: boolean;
  /** Touch replies open in a full-screen composer the user just asked for. */
  desktop: boolean;
}): boolean {
  return (
    !mount.savedReply || mount.requested || mount.restoredSend || !mount.desktop
  );
}

const FOCUSABLE = [
  'a[href]',
  'button',
  'input',
  'select',
  'textarea',
  '[contenteditable="true"]',
  '[contenteditable=""]',
  '[tabindex]',
  '[role="button"]',
  '[role="combobox"]',
  '[role="option"]',
  '[role="menuitem"]',
  '[role="tab"]',
].join(', ');

/** Keeps forward recipients focused through Lexical's deferred selection work. */
export function createReplyComposerFocus(options: {
  editor: Accessor<{ focus(): void } | undefined>;
  /** The note's editable root. */
  note: Accessor<HTMLElement | null | undefined>;
  container: Accessor<HTMLElement | undefined>;
  footer: Accessor<HTMLElement | undefined>;
  scrollContainer: Accessor<HTMLElement | undefined>;
  toInput: Accessor<HTMLInputElement | undefined>;
  expandRecipients: () => void;
}) {
  let bounceEditorFocusGrabs = false;
  const timers = new Set<ReturnType<typeof setTimeout>>();
  const frames = new Set<number>();
  let inputAt = Number.NEGATIVE_INFINITY;
  let movedOnAt = Number.NEGATIVE_INFINITY;
  function cancel() {
    for (const timer of timers) clearTimeout(timer);
    timers.clear();
    for (const frame of frames) cancelAnimationFrame(frame);
    frames.clear();
    bounceEditorFocusGrabs = false;
  }
  onCleanup(cancel);

  function afterQuoteLayout(callback: () => void) {
    const timer = setTimeout(() => {
      timers.delete(timer);
      callback();
    }, 100);
    timers.add(timer);
  }

  onMount(() => {
    const disarm = () => {
      bounceEditorFocusGrabs = false;
    };
    // A click, tap, Tab or Escape; one that takes the keyboard out of the note
    // moves the user on.
    const interacted = (movesOn: boolean) => {
      disarm();
      inputAt = Date.now();
      if (movesOn) movedOnAt = inputAt;
    };
    makeEventListener(
      document,
      'pointerdown',
      (event) => {
        const target = event.target;
        const inNote =
          target instanceof Node && !!options.note()?.contains(target);
        // A press on plain content, such as the second press of a
        // double-clicked Undo landing behind its closing notice, focuses
        // nothing.
        const focusesControl =
          target instanceof Element && !!target.closest(FOCUSABLE);
        interacted(!inNote && focusesControl);
      },
      true
    );
    makeEventListener(
      document,
      'keydown',
      (event) => {
        if (event.key === 'Tab' || event.key === 'Escape') interacted(true);
      },
      true
    );
    makeEventListener(
      document,
      'focusin',
      (event) => {
        if (!bounceEditorFocusGrabs) return;
        const target = event.target as Node;
        if (!options.container()?.contains(target)) {
          disarm();
        } else if (options.scrollContainer()?.contains(target)) {
          options.toInput()?.focus();
        }
      },
      true
    );
  });

  // `stillWanted` lets a caller drop the focus if the user moves on during
  // the layout delay.
  return {
    forward(stillWanted: () => boolean = () => true) {
      options.expandRecipients();
      afterQuoteLayout(() => {
        if (!stillWanted()) return;
        if (options.toInput()) {
          bounceEditorFocusGrabs = true;
          options.toInput()?.focus();
        }
        options.footer()?.scrollIntoView({ block: 'nearest' });
      });
    },
    reply(stillWanted: () => boolean = () => true) {
      afterQuoteLayout(() => {
        if (!stillWanted()) return;
        options.editor()?.focus();
        options.footer()?.scrollIntoView({ block: 'nearest' });
      });
    },
    /** Hands the body back after Undo, with the caret where the user left off. */
    resume(placeCaret: () => void, stillWanted: () => boolean = () => true) {
      // A forward's queued focus on To would otherwise win, or bounce this.
      cancel();
      afterQuoteLayout(() => {
        if (!stillWanted()) return;
        placeCaret();
        options.editor()?.focus();
        options.footer()?.scrollIntoView({ block: 'nearest' });
      });
    },
    editor(onFocused: () => void, stillWanted: () => boolean = () => true) {
      const editor = options.editor();
      if (!editor) return;
      const frame = requestAnimationFrame(() => {
        frames.delete(frame);
        if (!stillWanted()) return;
        editor.focus();
        onFocused();
      });
      frames.add(frame);
    },
    /** Drops focus still queued for the composer once the user has left it. */
    cancel,
    /** Whether a click, tap, `Tab` or `Escape` came after `at`. */
    inputSince: (at: number) => inputAt > at,
    /** Whether one came after `at` that took the user out of the note. */
    movedOnSince: (at: number) => movedOnAt > at,
  };
}
