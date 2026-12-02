import { UserCardTrigger } from '@core/component/UserCardTrigger';
import { CURSOR_BOT_HANDLE, isCursorBotId } from '@core/constant/cursorAgent';
import { getDisplayNameParts, macroIdToEmail, tryMacroId } from '@core/user';
import type { UserMentionDecoratorProps } from '@macro-inc/lexical-core';
import { useBotProfile } from '@queries/bots/profiles';
import { queryReadyGate } from '@queries/gate';
import { cn } from '@ui';
import { createEffect, createMemo, useContext } from 'solid-js';
import { LexicalWrapperContext } from '../../context/LexicalWrapperContext';
import { UPDATE_USER_DISPLAY_NAME_COMMAND } from '../../plugins';

function emailLocalPart(email: string): string {
  return email.split('@')[0] || email;
}

export function UserMention(props: UserMentionDecoratorProps) {
  const lexicalWrapper = useContext(LexicalWrapperContext);
  const selection = () => lexicalWrapper?.selection;

  const isSelectedAsNode = () => {
    const sel = selection();
    if (!sel) return false;
    return sel.type === 'node' && sel.nodeKeys.has(props.key);
  };

  // Convert String wrapper to primitive string
  const userId = () => String(props.userId);
  const propEmail = () => String(props.email);
  const propDisplayName = () => props.displayName?.trim() ?? '';

  const macroId = createMemo(() =>
    props.userId ? tryMacroId(userId()) : undefined
  );

  // An agent mention shows the agent's name as it is now; the name stored in
  // the mention is the one it had when it was written.
  const botId = () =>
    userId().startsWith('bot|') ? userId().slice('bot|'.length) : '';
  const bot = useBotProfile(botId);
  const botName = () =>
    botId() && queryReadyGate(bot) ? bot.data?.name : undefined;
  // Grok Build's mentions read as its handle, `@build`, including ones
  // written while it was Cursor; its card still shows its name.
  const botLabel = () =>
    isCursorBotId(botId()) ? CURSOR_BOT_HANDLE : botName();

  const email = createMemo(() => {
    const id = macroId();
    if (id) return macroIdToEmail(id);
    return propEmail();
  });

  const displayNameParts = createMemo(() => {
    const id = macroId();
    if (!id) return undefined;
    return getDisplayNameParts(id, { emailFallback: 'local-part' });
  });

  const mentionDisplayName = createMemo(() => {
    const parts = displayNameParts();
    return (
      botLabel() ||
      parts?.firstName ||
      propDisplayName() ||
      parts?.fullName ||
      emailLocalPart(propEmail())
    );
  });

  const tooltipDisplayName = createMemo(
    () => displayNameParts()?.fullName || botName() || mentionDisplayName()
  );

  // The live agent name is display only; the stored name stays as written.
  createEffect(() => {
    if (botId()) return;
    const nextDisplayName = mentionDisplayName().trim();
    if (!nextDisplayName || nextDisplayName === propDisplayName()) return;

    setTimeout(() => {
      lexicalWrapper?.editor?.dispatchCommand(
        UPDATE_USER_DISPLAY_NAME_COMMAND,
        {
          [userId()]: nextDisplayName,
        }
      );
    });
  });

  return (
    <UserCardTrigger
      placement="top"
      triggerAs="span"
      user={{
        displayName: tooltipDisplayName() || email() || propEmail(),
        email: email() || propEmail(),
        id: userId(),
      }}
      trigger={
        <span
          class={cn(
            'relative p-0.5 cursor-default rounded-md bg-accent/8 hover:bg-accent/20 focus:bg-accent/20 text-accent',
            isSelectedAsNode() && 'bg-active'
          )}
        >
          <span
            data-user-id={props.userId}
            data-email={props.email}
            data-display-name={mentionDisplayName()}
            data-user-mention="true"
          >
            @{mentionDisplayName()}
          </span>
        </span>
      }
    />
  );
}
