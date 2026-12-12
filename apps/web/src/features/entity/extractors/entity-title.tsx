import { displaySubject } from '@app/features/email-compose/core/subject-text';
import { channelListName } from '@channel/group-chat-name';
import { StaticMarkdown } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { unifiedListMarkdownTheme } from '@core/component/LexicalMarkdown/theme';
import { blockNameToDefaultFile } from '@core/constant/allBlocks';
import { formatDocumentName } from '@service-storage/util/filename';
import { type JSX, Show } from 'solid-js';
import { match } from 'ts-pattern';
import { type EntityData, isGithubPrEntity } from '../types/entity';
import { isSearchEntity, searchMatchedMember } from '../types/search';

function extractRawTitle(entity: EntityData): JSX.Element {
  return match<EntityData, JSX.Element>(entity)
    .with({ type: 'document' }, (e) =>
      formatDocumentName(e.name, e.fileType, {
        fullyQualifiedBlockName: true,
      })
    )
    .with({ type: 'initiative' }, (e) => e.name || 'Untitled project')
    .with({ type: 'project' }, (e) => e.name)
    .with({ type: 'channel' }, (e) => channelListName(e))
    .with({ type: 'channel_message' }, (e) =>
      channelListName({ name: e.channelName, channelType: e.channelType })
    )
    .with({ type: 'channel_thread' }, (e) => e.name)
    .with({ type: 'email' }, (e) => displaySubject(e.name))
    .with({ type: 'agent_session' }, (e) => e.name || 'Agent session')
    .with({ type: 'chat' }, (e) => e.name)
    .with({ type: 'call' }, (e) => e.name || blockNameToDefaultFile('call'))
    .with(
      { type: 'routine' },
      (e) => e.name || blockNameToDefaultFile('routine')
    )
    .when(isGithubPrEntity, (e) => (
      <>
        {e.metadata.name}{' '}
        <span class="text-ink-extra-muted font-normal">
          #{e.metadata.number}
        </span>
      </>
    ))
    .with({ type: 'foreign' }, (e) => e.name)
    .with({ type: 'crm_company' }, (e) => e.name || 'Unknown Company')
    .with(
      { type: 'crm_contact' },
      (e) => e.name || e.email || 'Unknown Contact'
    )
    .with({ type: 'calendar_event' }, (e) => e.name || '(No title)')
    .with(
      { type: 'database' },
      (entity) => entity.name || blockNameToDefaultFile('database')
    )
    .with(
      { type: 'form' },
      (entity) => entity.name || blockNameToDefaultFile('form')
    )
    .with({ type: 'harness' }, (entity) => entity.name)
    .with({ type: 'team' }, (entity) => entity.name)
    .exhaustive(() => 'Untitled');
}

function extractSearchHighlight(entity: EntityData): string | undefined {
  if (!isSearchEntity(entity)) return undefined;
  return entity.search.nameHighlight ?? undefined;
}

/** A search result's highlighted name is inert like its snippet: a highlight
 * splits a URL in the name, so a live link there would open only its first
 * part. */
export function EntityTitle(props: {
  entity: EntityData;
  /** For a row that draws the member in a column of its own. */
  hideMatchedMember?: boolean;
  /** The member a row that isn't a search result was found through, such
   * as a Cmd+K row; a search result carries its own. */
  matchedMember?: string;
}) {
  const matchedMember = () =>
    props.hideMatchedMember
      ? undefined
      : (props.matchedMember ?? searchMatchedMember(props.entity));
  const titleData = () => {
    const searchHighlight = extractSearchHighlight(props.entity);
    if (searchHighlight) {
      return {
        text: searchHighlight,
        isMarkdown: true,
      };
    }

    return {
      text: extractRawTitle(props.entity),
      isMarkdown: false,
    };
  };

  return (
    <Show
      when={matchedMember()}
      fallback={
        <Show
          when={titleData().isMarkdown}
          fallback={<span class="truncate">{titleData().text}</span>}
        >
          <StaticMarkdown
            inert
            markdown={titleData().text as string}
            theme={unifiedListMarkdownTheme}
            singleLine={true}
          />
        </Show>
      }
    >
      {(member) => (
        // The name gives way before the member, which keeps up to a third of
        // the row (its container) as in the wide row's member column.
        <span class="flex min-w-0 gap-1">
          <span class="min-w-0 truncate">{extractRawTitle(props.entity)}</span>
          <span class="ph-no-capture text-ink-extra-muted font-normal truncate max-w-[33cqw] shrink-0">
            {member()}
          </span>
        </span>
      )}
    </Show>
  );
}
