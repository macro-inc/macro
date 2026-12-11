/**
 * Find and replace, floating over the slide: matches across the deck in
 * reading order, each shown selected in its shape when visited.
 */

import { OfficeFindReplaceBar } from '@core/component/OfficeFindReplaceBar';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button } from '@ui/components/Button';
import { createMemo, createSignal } from 'solid-js';
import {
  findInDeck,
  replaceAllOps,
  replaceOps,
  type TextMatch,
} from '../core/find';
import { cellBox, tableGeometry } from '../core/table';
import type { EditorCommands } from '../primitives/create-editor-commands';
import type { PresentationSession } from '../primitives/create-presentation-session';
import type { SlideEditor } from '../primitives/create-slide-editor';

export function FindReplace(props: {
  replace: boolean;
  readonly: boolean;
  session: PresentationSession;
  editor: SlideEditor;
  commands: EditorCommands;
  onReplaceMode: (replace: boolean) => void;
  onClose: () => void;
}) {
  const [query, setQuery] = createSignal('');
  const [replacement, setReplacement] = createSignal('');
  const [matchCase, setMatchCase] = createSignal(false);
  const [wholeWord, setWholeWord] = createSignal(false);
  const [current, setCurrent] = createSignal(-1);
  let findInput: HTMLInputElement | undefined;

  const matches = createMemo(() => {
    const deck = props.session.outline();
    return deck
      ? findInDeck(deck, query(), {
          matchCase: matchCase(),
          wholeWord: wholeWord(),
        })
      : [];
  });

  /** Shows a match: its slide, its shape in text editing, the text selected. */
  async function reveal(match: TextMatch) {
    const { editor, session } = props;
    if (session.slideIndex() !== match.slideIndex)
      editor.goToSlide(match.slideIndex);
    const shape = editor.findShape(match.shape);
    if (!shape) return;
    if (match.cell) {
      const g = tableGeometry(shape);
      if (!g) return;
      await editor.startEditing(shape.id, undefined, {
        ref: match.cell,
        bounds: cellBox(shape, g, match.cell),
      });
    } else {
      await editor.startEditing(shape.id);
    }
    editor.selectText(
      { paragraph: match.paragraph, offset: match.start },
      { paragraph: match.paragraph, offset: match.end }
    );
    // Keep typing in the find field unless focus already moved inside the bar.
    if (!document.activeElement?.closest('[data-find-bar]')) {
      findInput?.focus();
    }
  }

  /** The first match at or after the current slide, moving `direction`. */
  function step(direction: 1 | -1) {
    const list = matches();
    if (list.length === 0) return;
    let next = current() + direction;
    if (current() < 0) {
      const here = props.session.slideIndex();
      next =
        direction > 0
          ? Math.max(
              0,
              list.findIndex((m) => m.slideIndex >= here)
            )
          : list.length - 1;
    }
    next = (next + list.length) % list.length;
    setCurrent(next);
    fireAndForget(reveal(list[next]), 'pptx-editor');
  }

  async function replaceOne() {
    if (props.readonly) return;
    const list = matches();
    const at = current();
    const match = list[at];
    if (!match) {
      step(1);
      return;
    }
    props.editor.stopEditing();
    await props.session.apply(replaceOps(match, replacement()));
    // The next match now sits at the same index.
    const after = matches();
    if (after.length === 0) {
      setCurrent(-1);
      return;
    }
    const next = Math.min(at, after.length - 1);
    setCurrent(next);
    fireAndForget(reveal(after[next]), 'pptx-editor');
  }

  async function replaceAll() {
    if (props.readonly) return;
    const list = matches();
    if (list.length === 0) return;
    props.editor.stopEditing();
    await props.session.apply(replaceAllOps(list, replacement()));
    setCurrent(-1);
  }

  const status = () => {
    if (!query()) return '';
    if (matches().length === 0) return 'No results';
    return `${current() < 0 ? '–' : current() + 1} of ${matches().length}`;
  };

  return (
    <OfficeFindReplaceBar
      floating
      query={query()}
      onQueryChange={(value) => {
        setQuery(value);
        setCurrent(-1);
      }}
      replacement={replacement()}
      onReplacementChange={setReplacement}
      status={status()}
      canNavigate={matches().length > 0}
      onPrev={() => step(-1)}
      onNext={() => step(1)}
      onClose={props.onClose}
      canEdit={!props.readonly}
      replacing={props.replace}
      onToggleReplace={() => props.onReplaceMode(!props.replace)}
      canReplace={matches().length > 0}
      canReplaceAll={matches().length > 0}
      onReplace={() => fireAndForget(replaceOne(), 'pptx-editor')}
      onReplaceAll={() => fireAndForget(replaceAll(), 'pptx-editor')}
      findInputRef={(el) => {
        findInput = el;
      }}
      ariaLabel="Find and replace"
      findPlaceholder="Find"
      findAriaLabel="Find"
      replacePlaceholder="Replace with"
      prevLabel="Previous"
      nextLabel="Next"
      closeLabel="Close"
      replaceAllButtonLabel="All"
      testIds={{
        root: 'pptx-find',
        findInput: 'pptx-find-input',
        status: 'pptx-find-count',
        replaceInput: 'pptx-replace-input',
        replaceAllButton: 'pptx-replace-all',
      }}
      options={
        <>
          <Button
            size="xs"
            variant="ghost"
            aria-pressed={matchCase()}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => {
              setMatchCase((v) => !v);
              setCurrent(-1);
            }}
          >
            Match case
          </Button>
          <Button
            size="xs"
            variant="ghost"
            aria-pressed={wholeWord()}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => {
              setWholeWord((v) => !v);
              setCurrent(-1);
            }}
          >
            Whole words
          </Button>
        </>
      }
    />
  );
}
