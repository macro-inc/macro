import { MACRO_AGENT_BOT_ID } from '@core/constant/macroAgent';
import { MACRO_NEW_BOT_ID } from '@core/constant/macroNew';
import type { MacroIds } from '../core/policy-source';

/** Macro's persona row on the Agents page and the bot policies key it by. */
export const MACRO_IDS: MacroIds = {
  persona: MACRO_AGENT_BOT_ID,
  agent: MACRO_NEW_BOT_ID,
};
