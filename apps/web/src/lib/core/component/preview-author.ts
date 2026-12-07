import { isBotPrincipalId } from '@core/constant/macroAgent';
import { type MacroId, tryMacroId } from '@core/user/macroId';
import { parseOwner } from '@entity/owner/owner';
import { isHexHyphenatedId } from '@queries/bots/bot-id';
import { firstPartyBotName } from '@queries/bots/first-party-bot-name';
import {
  getBotDisplayName,
  senderFromStorageId,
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

/**
 * Decide how a preview card's author byline should resolve without ever
 * falling back to a raw `bot|<uuid>` principal. Channel message contexts take
 * precedence over item owners so message mentions name the message sender.
 */
export function resolvePreviewAuthor(
  source: PreviewAuthorSource,
  resolveUserName: (id: MacroId) => string
): PreviewAuthorResolution | undefined {
  const { messageContext, owner } = source;

  if (messageContext) {
    if (messageContext.guest_name) {
      return { kind: 'text', text: `${messageContext.guest_name} (Guest)` };
    }

    const importedName = messageContext.imported_author?.name?.trim();
    if (importedName) {
      return { kind: 'text', text: importedName };
    }

    const sender =
      messageContext.sender ?? senderFromStorageId(messageContext.sender_id);
    const firstParty =
      firstPartyBotName(sender.id) ??
      firstPartyBotName(messageContext.sender_id);

    if (sender.type === 'bot' || firstParty) {
      if (sender.triggered_via) {
        return { kind: 'text', text: sender.triggered_via };
      }
      if (firstParty) {
        return { kind: 'text', text: firstParty };
      }
      if (isHexHyphenatedId(sender.id)) {
        return { kind: 'bot_message', message: messageContext };
      }
      return {
        kind: 'text',
        text: getBotDisplayName(messageContext.sender_id, sender) ?? 'Bot',
      };
    }

    if (messageContext.sender_id) {
      const macroId = tryMacroId(messageContext.sender_id);
      const text =
        (macroId ? resolveUserName(macroId) : '') ||
        messageContext.sender_id.replace('macro|', '');
      return text ? { kind: 'text', text } : undefined;
    }
  }

  const parsedOwner = parseOwner(owner);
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
