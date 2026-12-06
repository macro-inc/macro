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
  /**
   * Saves a name; the caller keeps saves in order. Resolves true once the
   * latest name asked for landed.
   */
  onRename: (name: string) => Promise<boolean>;
  onExit: (exit: DraftTitleExit) => void;
  /** False once the person moved focus elsewhere before this mounted. */
  canTakeFocus: () => boolean;
}) {
  let input!: HTMLInputElement;
  let asked = UNTITLED;
  /** The name known to have landed; a new database starts untitled. */
  let saved: string | undefined = UNTITLED;
  let saving = 0;
  /** Set on exit while a save runs: if that save fails, send it once more. */
  let retryIfFailed = false;
  let exited = false;

  const send = async (next: string) => {
    saving += 1;
    const landed = await props.onRename(next);
    saving -= 1;
    if (asked !== next || saving > 0) return;
    saved = landed ? next : undefined;
    if (landed || !retryIfFailed) return;
    retryIfFailed = false;
    fireAndForget(send(next), 'database-view');
  };
  /** `final` sends the name again when an earlier save of it failed. */
  const save = (final = false) => {
    rename.clear();
    const next = input.value.trim() || UNTITLED;
    if (final && next === asked && saved !== next && saving > 0)
      retryIfFailed = true;
    const retry = final && saved !== next && saving === 0;
    if (next === asked && !retry) return;
    asked = next;
    saved = undefined;
    fireAndForget(send(next), 'database-view');
  };
  const rename = debounce(() => save(), RENAME_DELAY_MS);
  const exit = (how: DraftTitleExit) => {
    if (exited) return;
    exited = true;
    save(true);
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
