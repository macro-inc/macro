import { debounce } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import { onMount } from 'solid-js';

const UNTITLED = 'Untitled database';
/** How long typing pauses before the name is saved. */
const RENAME_DELAY_MS = 400;

export type DraftTitleExit = 'firstCell' | 'leave' | 'blur';

/**
 * A just-created database's name: focused and empty, saved as it is typed.
 * An empty name keeps "Untitled database". Enter or ArrowDown moves on to the
 * first cell, Esc leaves the database.
 */
export function DatabaseDraftTitle(props: {
  /** Saves a name; answers whether it was saved. */
  onRename: (name: string) => Promise<boolean>;
  onExit: (exit: DraftTitleExit) => void;
  /** False once the person moved focus elsewhere before this mounted. */
  canTakeFocus: () => boolean;
}) {
  let input!: HTMLInputElement;
  let saved = UNTITLED;
  let exited = false;
  // One save at a time, so an older name can never land after a newer one.
  let saving = false;
  let again = false;

  const send = async (next: string) => {
    saving = true;
    if (await props.onRename(next)) saved = next;
    saving = false;
    if (!again) return;
    again = false;
    save();
  };
  const save = () => {
    rename.clear();
    if (saving) {
      again = true;
      return;
    }
    const next = input.value.trim() || UNTITLED;
    if (next === saved) return;
    fireAndForget(send(next), 'database-view');
  };
  const rename = debounce(save, RENAME_DELAY_MS);
  const exit = (how: DraftTitleExit) => {
    if (exited) return;
    exited = true;
    save();
    props.onExit(how);
  };

  onMount(() => {
    if (!props.canTakeFocus()) return;
    input.focus();
    input.select();
  });

  return (
    <input
      ref={input}
      type="text"
      aria-label="Database name"
      autocomplete="off"
      data-1p-ignore
      class="field-sizing-content w-full min-w-0 truncate bg-transparent text-[15px] leading-5 font-semibold outline-none placeholder:text-ink-placeholder"
      placeholder={UNTITLED}
      onInput={() => rename()}
      onBlur={() => exit('blur')}
      onKeyDown={(event) => {
        if (event.isComposing) return;
        if (event.key === 'Enter' || event.key === 'ArrowDown') {
          event.preventDefault();
          exit('firstCell');
        } else if (event.key === 'Escape') {
          event.preventDefault();
          exit('leave');
        }
      }}
    />
  );
}
