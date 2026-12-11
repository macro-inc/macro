import { CURSOR_BOT_ID } from '@core/constant/cursorAgent';
import { MACRO_AGENT_BOT_ID } from '@core/constant/macroAgent';
import { MACRO_CODER_BOT_ID } from '@core/constant/macroCoder';
import { MACRO_NEW_BOT_ID } from '@core/constant/macroNew';
import type { AgentsMode, ComposerMode } from './mode';

/**
 * What an agent is for. A coder writes code: it takes a repository and runs on
 * a coding runtime (Cursor's cloud agents, or a macrod daemon on someone's
 * machine). Every other agent chats from Macro's own in-memory harness.
 *
 * The harness decides the kind, because only a coding runtime can actually do
 * coding work. The one exception is a resident: a macrod agent saved as a chat
 * agent (`is_coding: false`), which lives on its machine and chats.
 */
export type AgentKind = 'agent' | 'coder';

/** Harness slugs that run inside Macro's process, with no coding runtime. */
const CHAT_HARNESSES: ReadonlySet<string> = new Set([
  'in-memory',
  'macro-inmem',
]);

/** Whether the harness is Macro's own agent, whose config options Macro defines. */
export function isMacroHarness(harness: string | null | undefined): boolean {
  return !!harness && CHAT_HARNESSES.has(harness);
}

export function isCoderHarness(harness: string | null | undefined): boolean {
  if (!harness) return false;
  return !CHAT_HARNESSES.has(harness);
}

export function kindForHarness(harness: string | null | undefined): AgentKind {
  return isCoderHarness(harness) ? 'coder' : 'agent';
}

/** A saved agent's kind: its harness's, unless it is a macrod resident. */
export function kindForAgent(
  harness: string | null | undefined,
  isCoding: boolean | null | undefined
): AgentKind {
  return harness === 'macrod' && isCoding === false
    ? 'agent'
    : kindForHarness(harness);
}

/** The first-party bots, whose kind is fixed by what mentioning them does. */
const SYSTEM_BOT_KINDS: ReadonlyMap<string, AgentKind> = new Map([
  [MACRO_AGENT_BOT_ID, 'agent'],
  [MACRO_NEW_BOT_ID, 'agent'],
  [MACRO_CODER_BOT_ID, 'coder'],
  [CURSOR_BOT_ID, 'coder'],
]);

export function systemBotKind(
  botId: string | null | undefined
): AgentKind | undefined {
  if (!botId) return undefined;
  const bare = botId.startsWith('bot|') ? botId.slice('bot|'.length) : botId;
  return SYSTEM_BOT_KINDS.get(bare);
}

export function modeForKind(kind: AgentKind): AgentsMode {
  return kind === 'coder' ? 'code' : 'chat';
}

export function kindForMode(mode: AgentsMode): AgentKind {
  return mode === 'code' ? 'coder' : 'agent';
}

/**
 * The composer mode an agent picked from the selector needs. Auto shows the
 * chat agents, so it keeps a chat agent; a pick of the other kind switches to
 * that agent's own mode.
 */
export function composerModeForAgent(
  mode: ComposerMode,
  kind: AgentKind
): ComposerMode {
  const shown: AgentKind = mode === 'code' ? 'coder' : 'agent';
  return shown === kind ? mode : modeForKind(kind);
}

/** Display nouns for headings and buttons. */
export function agentKindNoun(kind: AgentKind, plural = false): string {
  const noun = kind === 'coder' ? 'coding agent' : 'agent';
  return plural ? `${noun}s` : noun;
}
