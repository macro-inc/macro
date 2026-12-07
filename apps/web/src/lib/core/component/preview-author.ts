import { isBotPrincipalId } from '@core/constant/macroAgent';
import { type MacroId, tryMacroId } from '@core/user/macroId';
import { parseOwner } from '@entity/owner/owner';
import { isHexHyphenatedId } from '@queries/bots/bot-id';
import { firstPartyBotName } from '@queries/bots/first-party-bot-name';
import {
  getBotDisplayName,
  normalizeMessageSender,
} from '@queries/messages/message-sender';
import type { MessageContext } from '@queries/preview/types';
import { match } from 'ts-pattern';

export type PreviewAuthorResolution =
  | { kind: 'text'; text: string }
  | { kind: 'bot_message'; message: MessageContext }
  | { kind: 'bot_owner'; botId: string }
  | { kind: 'team_owner'; teamId: string };

export type PreviewAuthorSource = {
  messageContext?: MessageContext;
  owner?: string;
};

function resolveMessageAuthor(
  messageContext: MessageContext,
  resolveUserName: (id: MacroId) => string
): PreviewAuthorResolution | undefined {
  const guestName = messageContext.guest_name?.trim();
  if (guestName) {
    return { kind: 'text', text: `${guestName} (Guest)` };
  }
  if (messageContext.sender_id.startsWith('guest|')) {
    return { kind: 'text', text: 'Guest' };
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
    if (sender.triggered_via) {
      return { kind: 'text', text: sender.triggered_via };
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
    return {
      kind: 'text',
      text: getBotDisplayName(messageContext.sender_id, sender) ?? 'Bot',
    };
  }

  if (!messageContext.sender_id) return undefined;

  const macroId = tryMacroId(messageContext.sender_id);
  const text =
    (macroId ? resolveUserName(macroId) : '') ||
    messageContext.sender_id.replace('macro|', '');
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
    .with({ kind: 'unknown' }, ({ raw }) => ({
      kind: 'text' as const,
      // Malformed bot principals still never display their raw `bot|...` id;
      // plain email addresses and sender names from email previews pass through.
      text: isBotPrincipalId(raw) ? 'Bot' : raw,
    }))
    .exhaustive();
}

export function hasPreviewAuthor(source: PreviewAuthorSource): boolean {
  return resolvePreviewAuthor(source, () => '') !== undefined;
}
