import type { DateValue } from '@core/util/date';
import { isMatching, P } from 'ts-pattern';
import type { EntityData } from './entity';

type MarkdownHighlightLocation = {
  type: 'md';
  nodeId: string;
};

type PdfHighlightLocation = {
  type: 'pdf';
  searchPage: number;
  highlightTerms: string[];
  searchSnippet: string;
  searchRawQuery: string;
};

/** A hit in a Word document's live copy, in the chunk starting at a paragraph. */
type WordHighlightLocation = {
  type: 'docx';
  blockId: string;
  highlightTerms: string[];
  searchSnippet: string;
  searchRawQuery: string;
};

type ChannelMessageHighlightLocation = {
  type: 'channel';
  threadId?: string;
  messageId: string;
};

type EmailMessageHighlightLocation = {
  type: 'email';
  messageId: string;
};

type CallRecordSegmentHighlightLocation = {
  type: 'call_record';
  callId: string;
  transcriptId: string;
};

export type SearchLocation =
  | AgentMessageHighlightLocation
  | MarkdownHighlightLocation
  | PdfHighlightLocation
  | WordHighlightLocation
  | ChannelMessageHighlightLocation
  | EmailMessageHighlightLocation
  | CallRecordSegmentHighlightLocation;

type AgentMessageHighlightLocation = {
  type: 'agent';
  messageTurn: number;
  author: 'user' | 'agent';
};

type AgentContentHitData = {
  type: 'agent';
  content: string;
  location: AgentMessageHighlightLocation;
};

type DocxContentHitData = {
  type: 'docx';
  content: string;
  location: WordHighlightLocation;
};

export type ChannelContentHitData = {
  type: 'channel';
  id: string;
  content: string;
  senderId: string;
  sentAt: DateValue;
  location: ChannelMessageHighlightLocation;
};

type MdContentHitData = {
  type: 'md';
  content: string;
  location: MarkdownHighlightLocation;
};

type PdfContentHitData = {
  type: 'pdf';
  content: string;
  location: PdfHighlightLocation;
};

type GenericContentHitData = {
  type?: undefined;
  content: string;
  location?: never;
};

export type EmailContentHitData = {
  type: 'email';
  content: string;
  sender: string;
  senderId: string;
  sentAt: DateValue;
  location: EmailMessageHighlightLocation;
};

export type CallRecordContentHitData = {
  type: 'call_record';
  id: string;
  content: string;
  senderId: string;
  sentAt: DateValue;
  videoSeconds: number;
  location: CallRecordSegmentHighlightLocation;
};

export type DocumentContentHitData =
  | MdContentHitData
  | PdfContentHitData
  | DocxContentHitData
  | GenericContentHitData;

export type ContentHitData =
  | AgentContentHitData
  | DocumentContentHitData
  | ChannelContentHitData
  | EmailContentHitData
  | CallRecordContentHitData
  | GenericContentHitData;

export type SearchData = {
  nameHighlight: string | null;
  senderHighlightTerms: string[] | null;
  contentHitData: ContentHitData[] | null;
  source: 'local' | 'service';
  /** The other member this channel was found through, shown beside its
   * name: the address a word holding `@` found, or an outside member's name
   * or address. */
  matchedMember?: string;
};

export type WithSearch<T extends EntityData> = T & {
  search: SearchData;
};

export const isSearchEntity = <T extends EntityData>(
  entity: T
): entity is WithSearch<T> => 'search' in entity;

export const searchMatchedMember = (entity: EntityData) =>
  isSearchEntity(entity) ? entity.search.matchedMember : undefined;

export const isCallRecordHit = (
  hit: ContentHitData
): hit is CallRecordContentHitData => hit.type === 'call_record';

/** Content hits that carry sender + sent_at (channel / email / call_record). */
type HitWithSender =
  | ChannelContentHitData
  | EmailContentHitData
  | CallRecordContentHitData;

export const hitHasSender = isMatching({
  type: P.union('channel', 'email', 'call_record'),
}) as (hit: ContentHitData) => hit is HitWithSender;
