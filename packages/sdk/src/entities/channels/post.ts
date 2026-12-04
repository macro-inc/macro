import type { RichMessage } from '../../mentions';
import { MacroError, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import type { StaticAudio } from '../audio/audio';
import type { Document } from '../documents/document';
import type { StaticVideo } from '../files/video';
import type { StaticImage } from '../images/image';
import type { Channel } from './channel';
import type { Thread } from './thread';

/** What a posted message carries below its text, and who hears about it. */
export type PostOptions = {
  /** Static images, shown inline. */
  images?: StaticImage[];
  /** Macro documents, shown as file chips. */
  documents?: Document[];
  /** Audio files from `macro.audio.upload()`, played inline like a voice memo. */
  audio?: StaticAudio[];
  /** Videos in static file storage, such as `file.asVideo()`, played inline. */
  videos?: StaticVideo[];
  /**
   * Post without notifying anyone, mentioned people included: no push, email
   * or inbox entry. The message still appears in the channel for everyone.
   */
  silent?: boolean;
};

/**
 * Post a message using the endpoint supported by the caller's credentials.
 *
 * Most credentials use `POST /messages/channel/{id}`. User-owned bots without
 * an acting user instead use `POST /channels/{id}/webhook`, which authorizes
 * through channel membership. The bot owner is read from `GET /bots/me` and
 * cached by the client.
 *
 * The webhook endpoint takes content and `silent` only: the `mentions` list,
 * threads and attachments are dropped. `<m-*>` mention tags in the content
 * still render and notify, because the server extracts a bot's mentions from
 * its content. A user-owned bot gets the full API by acting as its owner with
 * `requestedAs`.
 *
 * Posting to a `Thread` puts the message in that thread; to a `Channel`, at the
 * channel root. One target rather than a channel plus a thread id, so the two
 * can't disagree.
 */
export async function postToChannel(
  client: MacroClient,
  target: Channel | Thread,
  body: RichMessage,
  {
    images = [],
    documents = [],
    audio = [],
    videos = [],
    silent = false,
  }: PostOptions = {},
): Promise<string> {
  const { channelId, thread } = resolve(target);
  const notification_policy = silent ? 'Silent' : 'Default';

  if (await hasEntityAccess(client)) {
    const { id } = unwrap(
      await client.storage.entityMessageCreate({
        path: { parent_type: 'channel', parent_id: channelId },
        body: {
          content: body.content,
          mentions: body.mentions,
          attachments: [
            ...images.map((image) => ({
              entity_type: STATIC_IMAGE,
              entity_id: image.id,
              width: image.width ?? null,
              height: image.height ?? null,
            })),
            ...documents.map((document) => ({
              entity_type: DOCUMENT,
              entity_id: document.id,
            })),
            ...audio.map((clip) => ({
              entity_type: STATIC_AUDIO,
              entity_id: clip.id,
            })),
            ...videos.map((video) => ({
              entity_type: STATIC_VIDEO,
              entity_id: video.id,
              width: video.width ?? null,
              height: video.height ?? null,
            })),
          ],
          thread_id: thread?.rootId ?? null,
          nonce: crypto.randomUUID(),
          notification_policy,
        },
      }),
    );
    return id;
  }

  if (
    images.length > 0 ||
    documents.length > 0 ||
    audio.length > 0 ||
    videos.length > 0
  ) {
    throw new MacroError(
      'a user-owned bot can only post via the channel webhook endpoint, which ' +
        'does not support attachments — use a team-owned bot, or requestedAs(user), ' +
        'to attach images or documents',
    );
  }

  if (thread) {
    throw new MacroError(
      'a user-owned bot can only post via the channel webhook endpoint, which ' +
        'does not support threads — use a team-owned bot, or requestedAs(user), ' +
        'to reply in a thread',
    );
  }

  const { message_id } = unwrap(
    await client.storage.postChannelBotWebhook({
      path: { channel_id: channelId },
      body: { content: body.content, notification_policy },
      // Not a claim to be acting as a user — no acting user is sent. The
      // header is required to parse but never read here (the route resolves
      // no access scope, only bot identity plus channel membership), and
      // `user` is the value that authenticates: the inherited default would
      // be `team`, which a user-owned bot is rejected for. If this route ever
      // moves onto entity access, this breaks — user scope without an acting
      // user is refused there.
      headers: { 'x-macro-bot-scope': 'user' },
    }),
  );
  return message_id;
}

/** Attachment type of an image in static file storage. */
const STATIC_IMAGE = 'static/image';

/** Attachment type of a video in static file storage, played inline. */
const STATIC_VIDEO = 'static/video';

/** Attachment type of a Macro document. */
const DOCUMENT = 'document';

/** Attachment type of audio in static file storage, played inline. */
const STATIC_AUDIO = 'static/audio';

/** Split a target into the channel to post in and the thread to post under. */
function resolve(target: Channel | Thread): {
  channelId: string;
  thread?: Thread;
} {
  return 'rootId' in target
    ? { channelId: target.channelId, thread: target }
    : { channelId: target.id };
}

/**
 * Whether this credential resolves to a scope the entity-access routes accept.
 *
 * User tokens always do. A bot does when it acts for a user, or when it is
 * team-owned — a team-owned bot's participant row grants its role in any
 * channel, so membership alone is enough there too.
 */
async function hasEntityAccess(client: MacroClient): Promise<boolean> {
  if (client.authConfig.type !== 'bot' || client.hasActingUser()) return true;
  const { owner } = await client.selfBot();
  return owner?.type === 'team';
}
