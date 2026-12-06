/**
 * Speaker notes for the current slide. Every keystroke goes to the engine
 * at once (`onType`); `onDone` ends the typing burst (one undo step) and
 * resolves once what was typed has been applied. What was typed shows until
 * the stored notes match it.
 */

import { fireAndForget } from '@core/util/fireAndForget';
import { createEffect, createSignal, on, onCleanup } from 'solid-js';

export function NotesPanel(props: {
  /** Identifies the slide, so a draft never leaks onto another one. */
  slideId: number;
  notes: string;
  readonly: boolean;
  onType: (slideId: number, text: string) => void;
  onDone: () => Promise<void>;
}) {
  /** What was typed, shown until the engine has applied all of it. */
  const [draft, setDraft] = createSignal<{
    slideId: number;
    text: string;
  } | null>(null);

  const done = () => {
    const d = draft();
    if (!d) return;
    fireAndForget(
      (async () => {
        await props.onDone();
        if (draft() === d) setDraft(null);
      })(),
      'pptx-editor'
    );
  };
  onCleanup(done);

  // Once the stored notes hold exactly what was typed, the draft has done its
  // job: drop it, so a later change from someone else shows.
  createEffect(
    on(
      () => props.notes,
      (notes) => {
        const d = draft();
        if (d && d.slideId === props.slideId && d.text === notes)
          setDraft(null);
      }
    )
  );

  const value = () => {
    const d = draft();
    return d && d.slideId === props.slideId ? d.text : props.notes;
  };

  return (
    <div class="flex h-28 shrink-0 flex-col border-edge-muted border-t bg-panel">
      <label
        class="px-3 pt-1.5 font-medium text-ink-muted text-xs"
        for="pptx-notes"
      >
        Speaker notes
      </label>
      <textarea
        id="pptx-notes"
        data-testid="pptx-notes"
        data-pptx-region="notes"
        class="min-h-0 flex-1 resize-none bg-transparent px-3 py-1 text-ink text-sm outline-none placeholder:text-ink-placeholder"
        placeholder={props.readonly ? 'No notes' : 'Click to add notes'}
        readOnly={props.readonly}
        value={value()}
        onInput={(e) => {
          if (draft() && draft()!.slideId !== props.slideId) done();
          const text = e.currentTarget.value;
          setDraft({ slideId: props.slideId, text });
          props.onType(props.slideId, text);
        }}
        onBlur={done}
        onKeyDown={(e) => e.stopPropagation()}
      />
    </div>
  );
}
