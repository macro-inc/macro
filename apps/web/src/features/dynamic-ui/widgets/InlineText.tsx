import { StaticMarkdown } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { inlineWrappingMarkdownTheme } from '@core/component/LexicalMarkdown/theme';
import { Show } from 'solid-js';
import { readableText } from '../core/dates';

/** A Macro mention or date tag an agent writes into text. */
const TAG = /<m-[a-z-]+>/;

/**
 * A widget's short text as it reads: an item, person or date an agent
 * tagged in it draws as the chat draws it, inline; untagged text stays plain,
 * with its ISO days read as dates.
 */
export function InlineText(props: { text: string | null | undefined }) {
  const text = () => props.text ?? '';
  return (
    <Show when={TAG.test(text())} fallback={readableText(text())}>
      <StaticMarkdown
        markdown={text()}
        theme={inlineWrappingMarkdownTheme}
        target="internal"
      />
    </Show>
  );
}
