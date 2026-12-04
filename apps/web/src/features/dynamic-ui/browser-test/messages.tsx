import { StaticMarkdown } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { unifiedListMarkdownTheme } from '@core/component/LexicalMarkdown/theme';
import { createSignal, For } from 'solid-js';
import { CollectionCard } from '../../agent-cards/components/collection';
import { PlainRow } from '../widgets/PlainRow';

/** Made-up support replies, as a list of channel messages shows them. */
const GROUPS = [
  {
    title: 'Acme support',
    messages: [
      {
        author: 'Ada Lovelace',
        snippet:
          'Agent instructions can’t be edited yet. Until they can, a **routine** that posts the reminder every morning does the same job, and I linked the feature task so you can follow it: https://example.com/a/very/long/link/that/would/otherwise/overflow/the/row',
      },
      { author: 'Ada Lovelace', snippet: 'Sorry about that, taking a look.' },
    ],
  },
  {
    title: 'Globex support',
    messages: [
      {
        author: 'AnAuthorWithAnUnbrokenNameThatIsFarTooLongForANarrowPhoneRow',
        snippet: 'We swapped the transcription model; tell us how it sounds.',
      },
    ],
  },
];

export function Messages() {
  const [opened, setOpened] = createSignal('');
  return (
    <>
      <div id="results" class="flex w-full flex-col gap-3">
        <For each={GROUPS}>
          {(group) => (
            <CollectionCard
              title={group.title}
              count={group.messages.length + 1}
              icon="channel"
              state="ready"
            >
              <For each={group.messages}>
                {(message) => (
                  <PlainRow
                    icon="channel"
                    title={message.author}
                    label={`Open message from ${message.author} in ${group.title}`}
                    body={
                      <StaticMarkdown
                        inert
                        singleLine
                        markdown={message.snippet}
                        theme={unifiedListMarkdownTheme}
                      />
                    }
                    meta={`${group.title} · Dec 3, 2026`}
                    onOpen={() => setOpened(message.snippet)}
                  />
                )}
              </For>
              <PlainRow
                icon="channel"
                title="Message"
                meta="Channel message · You don't have access"
                muted
              />
            </CollectionCard>
          )}
        </For>
      </div>
      <output aria-label="Opened message" class="sr-only">
        {opened()}
      </output>
    </>
  );
}
