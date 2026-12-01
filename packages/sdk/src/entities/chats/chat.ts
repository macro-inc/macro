import type {
  GetChatHistoryHandlerResponses,
  GetChatResponses,
  HttpSendChatMessageRequest,
} from '../../../generated/cognition/types.gen';
import { type Mentionable, type MentionPart, wrapXml } from '../../mentions';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { PropertiedEntity } from '../entity';
import { Project } from '../projects/project';
import type { EntityReference } from '../reference';
import { entitySearch } from '../search/options';
import type { ChatHit } from '../search/types';
import { EntityAccess } from '../sharing/access';
import {
  type SharePermissionOptions,
  sharePermissionBody,
} from '../sharing/permissions';
import { ChatGeneration, ChatMessage } from './generation';

type ChatDetail = GetChatResponses[200]['chat'];

type ChatHistory = GetChatHistoryHandlerResponses[200]['conversation'];

/** A Macro AI chat. */
export class Chat extends PropertiedEntity<ChatDetail> implements Mentionable {
  /**
   * Send a message and start a background generation. Tools may perform writes.
   *
   * @write
   * @openworld
   */
  async send(
    options: Omit<
      HttpSendChatMessageRequest,
      'chat_id' | 'attachments' | 'additional_instructions'
    > & { attachments?: EntityReference[]; additionalInstructions?: string },
  ): Promise<ChatGeneration> {
    const { attachments, additionalInstructions, ...rest } = options;
    const result = await this.mutate((c) =>
      c.cognition.sendChatMessage({
        body: {
          ...rest,
          chat_id: this.id,
          additional_instructions: additionalInstructions,
          attachments: attachments?.map((a) => ({
            entity_id: a.entity.id,
            entity_type: a.type,
          })),
        },
      }),
    );
    const chat = Chat.byId(this.client, result.chat_id);
    return ChatGeneration.byId(
      this.client,
      chat,
      result.stream_id,
      ChatMessage.byId(this.client, chat, result.message_id),
    );
  }

  /** Access requests and direct user grants. */
  readonly access = new EntityAccess(this.client, 'chat', this);

  /** Favorites identify chats as `chat`. */
  readonly entityType = 'chat';

  /** The properties service identifies chats as `CHAT`. */
  protected readonly propertyEntityType = 'CHAT';

  protected async fetch(): Promise<ChatDetail> {
    const { chat } = unwrap(
      await this.client.cognition.getChat({ path: { chat_id: this.id } }),
    );
    return chat;
  }

  /** A handle to a chat by id. Details load on first access. */
  static byId(client: MacroClient, id: string): Chat {
    return new Chat(client, id);
  }

  /**
   * A handle seeded from a search hit: its name, times and project read without a request.
   *
   * @internal
   */
  static fromSearchHit(client: MacroClient, hit: ChatHit): Chat {
    return new Chat(client, hit.chat_id).withListed({
      name: hit.name,
      createdAt: hit.metadata?.created_at,
      updatedAt: hit.metadata?.updated_at,
      projectId: hit.metadata?.project_id ?? undefined,
    });
  }

  /** Create a chat, optionally named and attached to a project. */
  static async create(
    client: MacroClient,
    opts?: { name?: string; project?: Project },
  ): Promise<Chat> {
    const { id } = unwrap(
      await client.cognition.createChat({
        body: {
          name: opts?.name ?? null,
          projectId: opts?.project?.id ?? null,
        },
      }),
    );
    return new Chat(client, id);
  }

  /** The chat's display name. */
  readonly name = this.field('name');

  /** The model used to generate the chat (`provider/model` id), if set. */
  readonly model = this.field('model');

  /** The project this chat belongs to, if any. */
  readonly project = this.mappedField('projectId', (id) =>
    id ? Project.byId(this.client, id) : undefined,
  );

  /** When the chat was created. */
  readonly createdAt = this.field('createdAt');

  /** When the chat was last updated. */
  readonly updatedAt = this.field('updatedAt');

  /** The messages in the chat, with their attachments. */
  readonly messages = this.field('messages');

  /**
   * Sharing configuration.
   *
   * @readonly
   */
  async sharePermissions() {
    return unwrap(
      await this.client.cognition.getChatPermissions({
        path: { chat_id: this.id },
      }),
    );
  }

  /**
   * Change who can open the chat: the link share and its access level, the
   * owner's team, and channel grants. Omitted fields are left as they are.
   *
   * @write
   * @idempotent
   */
  async updateSharePermissions(options: SharePermissionOptions): Promise<void> {
    await this.mutate((c) =>
      c.cognition.patchChat({
        path: { chat_id: this.id },
        body: { sharePermission: sharePermissionBody(options) },
      }),
    );
  }

  /**
   * Rename the chat.
   *
   * @write
   * @idempotent
   */
  async rename(name: string): Promise<void> {
    await this.mutate((c) =>
      c.cognition.patchChat({
        path: { chat_id: this.id },
        body: { name },
      }),
    );
  }

  /**
   * Delete the chat. Soft by default (reversible with {@link restore});
   * pass `permanent: true` to delete irreversibly.
   *
   * @destructive
   * @idempotent
   */
  async delete(opts?: { permanent?: boolean }): Promise<void> {
    await this.mutate((c) =>
      opts?.permanent
        ? c.cognition.permanentlyDeleteChat({ path: { chat_id: this.id } })
        : c.cognition.deleteChat({ path: { chat_id: this.id } }),
    );
  }

  /**
   * Copy the chat, returning a handle to the new copy.
   *
   * @write
   */
  async copy(): Promise<Chat> {
    const { id } = await this.mutate((c) =>
      c.cognition.copyChat({ path: { chat_id: this.id } }),
    );
    return new Chat(this.client, id);
  }

  /**
   * Restore a soft-deleted chat.
   *
   * @write
   * @idempotent
   */
  async restore(): Promise<void> {
    await this.mutate((c) =>
      c.cognition.revertDeleteChat({ path: { chat_id: this.id } }),
    );
  }

  /**
   * The chat's conversation history: titled records of messages with attachment ids.
   *
   * @readonly
   */
  async history(): Promise<ChatHistory> {
    const { conversation } = unwrap(
      await this.client.cognition.getChatHistoryHandler({
        path: { chat_id: this.id },
      }),
    );
    return conversation;
  }

  /**
   * The chat's URL in the Macro web app.
   *
   * @readonly
   */
  webUrl(): string {
    return `${this.client.webAppUrl}/app/chat/${this.id}`;
  }

  /** Identity, loaded detail and {@link webUrl}, so serialized handles carry their link. */
  override toJSON() {
    return { ...super.toJSON(), url: this.webUrl() };
  }

  /** Search chats by name and content, most relevant first, auto-paginated; `maxItems` caps the total. */
  static search = entitySearch({
    filters: { chat_filters: {} },
    type: 'chat',
    make: (client, hit) => Chat.fromSearchHit(client, hit),
  });

  /**
   * Render this chat as a mention for a message body.
   *
   * @readonly
   */
  toMention(): MentionPart {
    return {
      tag: wrapXml('m-document-mention', {
        documentId: this.id,
        documentName:
          this.detail.peek()?.name ?? this.detail.listedField('name') ?? '',
        blockName: 'chat',
        blockParams: {},
      }),
      mention: { entity_type: 'chat', entity_id: this.id },
    };
  }
}
