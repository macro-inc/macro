import {
  modelProvider,
  type Provider,
  providerLogo,
} from '@core/component/AI/component/ProviderIcon';
import {
  type FirstPartyBotMark,
  firstPartyBotMark,
} from '@core/component/firstPartyBotMark';
import { isCodexBotId } from '@core/constant/codexAgent';
import { isCursorBotId } from '@core/constant/cursorAgent';
import MacroLogo from '@icon/macro-logo.svg';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import ClaudeIcon from '@icon/wide-claude.svg';
import CodexIcon from '@icon/wide-codex-ide.svg';
import CursorIcon from '@icon/wide-cursor-ide.svg';
import type { Component, ComponentProps } from 'solid-js';

/** The mark a session reference wears, and the text color that tints it. */
export type AgentSessionMark = {
  Icon: Component<ComponentProps<'svg'>>;
  class: string;
};

const CLAUDE: AgentSessionMark = {
  Icon: ClaudeIcon,
  class: 'text-brand-claude',
};
const CODEX: AgentSessionMark = { Icon: CodexIcon, class: 'text-ink' };
const CURSOR: AgentSessionMark = { Icon: CursorIcon, class: 'text-ink' };
const MACRO: AgentSessionMark = { Icon: MacroLogo, class: 'text-accent' };
/** Harnesses Macro ships no logo for (OpenCode, OpenClaw, Hermes, ...). */
const GENERIC: AgentSessionMark = { Icon: SparkleIcon, class: 'text-chat' };

/**
 * A session on Macro's own runtime wears its model's provider: Claude in the
 * orange Claude Code sessions wear, the others in ink.
 */
const BY_PROVIDER: Record<Provider, AgentSessionMark> = {
  anthropic: CLAUDE,
  openai: { Icon: providerLogo('openai'), class: 'text-ink' },
  google: { Icon: providerLogo('google'), class: 'text-ink' },
  kimi: { Icon: providerLogo('kimi'), class: 'text-ink' },
  deepseek: { Icon: providerLogo('deepseek'), class: 'text-ink' },
  muse: { Icon: providerLogo('muse'), class: 'text-ink' },
};

/**
 * Harness slugs as the service stamps them (`claude-code`, `codex-cloud`,
 * `macro-inmem`) and as the fold's enum spells them (`claude_code`).
 */
const BY_HARNESS: Record<string, AgentSessionMark> = {
  'claude-code': CLAUDE,
  claude: CLAUDE,
  codex: CODEX,
  'codex-cloud': CODEX,
  cursor: CURSOR,
  macro: MACRO,
  'macro-inmem': MACRO,
  'in-memory': MACRO,
  sandbox: MACRO,
};

function fromFirstParty(mark: FirstPartyBotMark): AgentSessionMark {
  return {
    Icon: mark.Icon,
    class: mark.tone === 'accent' ? 'text-accent' : 'text-ink',
  };
}

/**
 * The brand mark for the agent running a session: Claude in its orange for
 * Claude Code, Codex, Cursor, or, for Macro's own runtime, the provider of the
 * model it runs on (Macro's mark when the model names none). A static lookup
 * over fields the caller already has, so a chip costs no extra request.
 * First-party Cursor and Codex bots win over the harness, which older rows
 * stamped with the sandboxed-coder default.
 */
export function agentSessionMark(session?: {
  harness?: string | null;
  botId?: string | null;
  model?: string | null;
}): AgentSessionMark {
  const mark = runtimeMark(session);
  if (mark.Icon !== MacroLogo) return mark;
  const provider = modelProvider(session?.model);
  return provider ? BY_PROVIDER[provider] : mark;
}

function runtimeMark(session?: {
  harness?: string | null;
  botId?: string | null;
}): AgentSessionMark {
  const botId = session?.botId ?? undefined;
  if (botId && isCursorBotId(botId)) return CURSOR;
  if (botId && isCodexBotId(botId)) return CODEX;
  const harness = session?.harness?.trim().toLowerCase().replaceAll('_', '-');
  const byHarness = harness ? BY_HARNESS[harness] : undefined;
  if (byHarness) return byHarness;
  const firstParty = firstPartyBotMark(botId);
  return firstParty ? fromFirstParty(firstParty) : GENERIC;
}
