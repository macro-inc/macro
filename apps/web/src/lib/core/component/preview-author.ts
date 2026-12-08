import { isBotPrincipalId } from '@core/constant/macroAgent';
import { type MacroId, tryMacroId } from '@core/user/macroId';
import { botOwnerName, parseOwner } from '@entity/owner/owner';
import { isHexHyphenatedId } from '@queries/bots/bot-id';
import { firstPartyBotName } from '@queries/bots/first-party-bot-name';
import { normalizeMessageSender } from '@queries/messages/message-sender';
import type { MessageContext } from '@queries/preview/types';
import type { MessageSender } from '@service-storage/messages';
import { match } from 'ts-pattern';

export type PreviewAuthorResolution =
  | { kind: 'text'; text: string }
  | { kind: 'guest'; name?: string }
  | { kind: 'bot_fallback' }
  | { kind: 'bot_message'; message: MessageContext }
  | { kind: 'bot_owner'; botId: string }
  | { kind: 'team_owner'; teamId: string };

export type PreviewAuthorSource = {
  messageContext?: MessageContext;
  owner?: string;
};

/**
 * Resolve a non-empty display name for a bot message sender. Returns
 * `undefined` when the sender has no non-blank name so callers can render a
 * translated fallback.
 */
export function resolveBotMessageName(
  senderId: string,
  sender: MessageSender
): string | undefined {
  const triggeredVia = sender.triggered_via?.trim();
  if (triggeredVia) return triggeredVia;

  const name = sender.name?.trim();
  if (name) return name;

  return firstPartyBotName(sender.id) ?? firstPartyBotName(senderId);
}

/**
 * Resolve a non-empty display name for a bot owner profile. Returns
 * `undefined` when the profile's stored name is empty or whitespace-only.
 */
export function resolveBotOwnerName(profile: {
  name: string;
  deleted: boolean;
}): string | undefined {
  const name = profile.name.trim();
  if (!name) return undefined;
  return botOwnerName({ name, deleted: profile.deleted });
}

function resolveBotMessageAuthor(
  messageContext: MessageContext,
  sender: MessageSender,
  firstParty: string | undefined
): PreviewAuthorResolution {
  const triggeredVia = sender.triggered_via?.trim();
  if (triggeredVia) {
    return { kind: 'text', text: triggeredVia };
  }
  if (firstParty) {
    return { kind: 'text', text: firstParty };
  }

  const botId =
    sender.type === 'bot'
      ? sender.id
      : messageContext.sender_id.slice('bot|'.length);
  if (isHexHyphenatedId(botId)) {
    return { kind: 'bot_message', message: messageContext };
  }

  const fallbackName = resolveBotMessageName(messageContext.sender_id, sender);
  return fallbackName
    ? { kind: 'text', text: fallbackName }
    : { kind: 'bot_fallback' };
}

function resolveMessageAuthor(
  messageContext: MessageContext,
  resolveUserName: (id: MacroId) => string
): PreviewAuthorResolution | undefined {
  const guestName = messageContext.guest_name?.trim();
  if (guestName) {
    return { kind: 'guest', name: guestName };
  }
  if (messageContext.sender_id.startsWith('guest|')) {
    return { kind: 'guest' };
  }

  const importedName = messageContext.imported_author?.name?.trim();
  if (importedName) {
    return { kind: 'text', text: importedName };
  }

  const sender = normalizeMessageSender(messageContext).sender;
  const firstParty =
    firstPartyBotName(sender.id) ?? firstPartyBotName(messageContext.sender_id);

  if (
    sender.type === 'bot' ||
    firstParty ||
    isBotPrincipalId(messageContext.sender_id)
  ) {
    return resolveBotMessageAuthor(messageContext, sender, firstParty);
  }

  if (!messageContext.sender_id) return undefined;

  const macroId = tryMacroId(messageContext.sender_id);
  const text = (
    (macroId ? resolveUserName(macroId) : '') ||
    messageContext.sender_id.replace('macro|', '')
  ).trim();
  return text ? { kind: 'text', text } : undefined;
}

/**
 * Decide how a preview card's author byline should resolve without ever
 * falling back to a raw `bot|<uuid>` principal. Channel message contexts take
 * precedence over item owners so message mentions name the message sender.
 */
export function resolvePreviewAuthor(
  source: PreviewAuthorSource,
  resolveUserName: (id: MacroId) => string
): PreviewAuthorResolution | undefined {
  if (source.messageContext) {
    const messageAuthor = resolveMessageAuthor(
      source.messageContext,
      resolveUserName
    );
    if (messageAuthor) return messageAuthor;
  }

  const parsedOwner = parseOwner(source.owner);
  if (!parsedOwner) return undefined;

  return match(parsedOwner)
    .with({ kind: 'user' }, ({ id }) => ({
      kind: 'text' as const,
      text: resolveUserName(id) || id.slice('macro|'.length),
    }))
    .with({ kind: 'bot' }, ({ botId }) => {
      const firstParty = firstPartyBotName(botId);
      if (firstParty) return { kind: 'text' as const, text: firstParty };
      return { kind: 'bot_owner' as const, botId };
    })
    .with({ kind: 'team' }, ({ teamId }) => ({
      kind: 'team_owner' as const,
      teamId,
    }))
    .with({ kind: 'unknown' }, ({ raw }) => {
      // Malformed bot principals still never display their raw `bot|...` id;
      // plain email addresses and sender names from email previews pass through.
      if (isBotPrincipalId(raw)) {
        return { kind: 'bot_fallback' as const };
      }
      const text = raw.trim();
      return text ? { kind: 'text' as const, text } : undefined;
    })
    .exhaustive();
}

export function hasPreviewAuthor(source: PreviewAuthorSource): boolean {
  return resolvePreviewAuthor(source, () => '') !== undefined;
}
