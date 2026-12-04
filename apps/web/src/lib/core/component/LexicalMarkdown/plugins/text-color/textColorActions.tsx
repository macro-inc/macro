import { TEXT_COLORS, type TextColor } from '@macro-inc/lexical-core';
import type { Accessor } from 'solid-js';
import { TextColorSwatch } from '../../component/misc/TextColorSwatch';
import { type Action, ActionCategory } from '../actions/types';
import { rememberTextColor } from './recentTextColors';
import {
  $applyTextColorToBlock,
  choiceColors,
  type TextColorChoice,
} from './textColor';
import { textColorLabel } from './textColorLabels';

function textColorAction(
  choice: TextColorChoice,
  userId: Accessor<string | undefined>
): Action {
  const { kind, color } = choice;
  const colorKeyword = color ?? 'default';
  return {
    id: `${kind}-color-${colorKeyword}`,
    get name() {
      return textColorLabel(choice);
    },
    keywords:
      kind === 'text'
        ? [colorKeyword, 'color', 'text color']
        : [`${colorKeyword} background`, 'background', 'highlight'],
    category: ActionCategory.FORMAT,
    icon: (props) => (
      <TextColorSwatch colors={choiceColors(choice)} class={props.class} />
    ),
    action: (editor) => {
      editor.update(() => {
        $applyTextColorToBlock(choice);
      });
      const user = userId();
      if (user) rememberTextColor(user, choice);
    },
  };
}

/**
 * Slash commands that color the current block's text, as `/red` and
 * `/red background`, plus Default for each kind to remove it.
 */
export function createTextColorActions(
  userId: Accessor<string | undefined>
): Action[] {
  const colors: Array<TextColor | null> = [null, ...TEXT_COLORS];
  return (['text', 'background'] as const).flatMap((kind) =>
    colors.map((color) => textColorAction({ kind, color }, userId))
  );
}
