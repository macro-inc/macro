import type { Span } from '@macro-inc/observability';
import type { Result } from 'neverthrow';
import type { AccessChangeError, ItemAccessChange } from '../core/bulk-access';
import type { ShareEvent, ShareMention } from '../core/delivery-plan';
import type {
  ChannelAccessChange,
  ChannelAccessError,
  ShareItemRef,
} from '../core/share-item';

export type OutgoingMessage = {
  readonly channelId: string;
  readonly messageId: string;
  readonly items: readonly ShareItemRef[];
  readonly text: string;
  readonly mentions: readonly ShareMention[];
};

export type SentMessage = {
  readonly open: () => void;
};

export type DeliveryError = { readonly kind: 'failed' };

/** Each call's requests join the span it is given. */
export type ShareDeliveryContext = {
  readonly resolvePeopleChannel: (
    userIds: readonly string[],
    span: Span
  ) => Promise<Result<string, DeliveryError>>;
  readonly send: (
    message: OutgoingMessage,
    span: Span
  ) => Promise<Result<SentMessage, DeliveryError>>;
  readonly changeChannelAccess: (
    item: ShareItemRef,
    change: ChannelAccessChange,
    span: Span
  ) => Promise<Result<void, ChannelAccessError>>;
  readonly track: (event: ShareEvent) => void;
};

/** What a bulk access change needs; each call's requests join the span it is given. */
export type BulkAccessContext = {
  readonly apply: (
    change: ItemAccessChange,
    span: Span
  ) => Promise<Result<void, AccessChangeError>>;
  /** Reads the items' access again, settling once it is current. */
  readonly refresh: (
    items: readonly ShareItemRef[],
    span: Span
  ) => Promise<void>;
};
