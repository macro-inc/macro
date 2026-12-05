import { displaySubject } from '@app/features/email-compose/core/subject-text';
import { channelListName } from '@channel/group-chat-name';
import { StaticMarkdown } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { unifiedListMarkdownTheme } from '@core/component/LexicalMarkdown/theme';
import { blockNameToDefaultFile } from '@core/constant/allBlocks';
import { formatDocumentName } from '@service-storage/util/filename';
import { type JSX, Show } from 'solid-js';
import { match } from 'ts-pattern';
import { type EntityData, isGithubPrEntity } from '../types/entity';
import { isSearchEntity, searchMemberAddress } from '../types/search';

/**
 * The title a row shows for an entity, as text: what Cmd+F in a list matches
 * and highlights. A pull request's number is drawn beside it separately.
 */
export function entityTitleText(entity: EntityData): string {
  return match<EntityData, string>(entity)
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
    .when(isGithubPrEntity, (e) => e.metadata.name)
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

/**
 * Everything a list row shows for an entity as text, title first: the text
 * Cmd+F in a list matches. Secondary fields are the ones rows print: an
 * email's sender, a contact's email and company, a company's domains.
 */
export function entityFindText(entity: EntityData): string {
  const secondary: Array<string | null | undefined> = [];
  if (entity.type === 'email') {
    secondary.push(entity.senderName, entity.senderEmail);
  } else if (entity.type === 'crm_contact') {
    secondary.push(entity.email, entity.companyName);
  } else if (entity.type === 'crm_company') {
    secondary.push(...entity.domains.map((domain) => domain.domain));
  }
  return [entityTitleText(entity), ...secondary].filter(Boolean).join('\n');
}

function extractRawTitle(entity: EntityData): JSX.Element {
  if (!isGithubPrEntity(entity)) return entityTitleText(entity);
  return (
    <>
      {entity.metadata.name}{' '}
      <span class="text-ink-extra-muted font-normal">
        #{entity.metadata.number}
      </span>
    </>
  );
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
  /** For a row that draws the address in a column of its own. */
  hideMemberAddress?: boolean;
}) {
  const memberAddress = () =>
    props.hideMemberAddress ? undefined : searchMemberAddress(props.entity);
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
      when={memberAddress()}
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
      {(address) => (
        <span class="truncate">
          {extractRawTitle(props.entity)}{' '}
          <span class="ph-no-capture text-ink-extra-muted font-normal">
            {address()}
          </span>
        </span>
      )}
    </Show>
  );
}
