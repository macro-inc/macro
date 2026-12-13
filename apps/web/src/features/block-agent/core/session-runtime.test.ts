import { CODEX_BOT_ID } from '@core/constant/codexAgent';
import { CURSOR_BOT_ID } from '@core/constant/cursorAgent';
import { MACRO_CODER_BOT_ID } from '@core/constant/macroCoder';
import { MACRO_NEW_BOT_ID } from '@core/constant/macroNew';
import { describe, expect, it } from 'vitest';
import { sessionRunsOnMachine } from './session-runtime';

const PERSONA = '00000000-0000-0000-0000-0000000a6e17';

describe('sessionRunsOnMachine', () => {
  it.each(['macrod', 'opencode', ''])(
    'puts a %s session on a machine',
    (harness) => {
      expect(sessionRunsOnMachine({ botId: PERSONA, harness })).toBe(true);
    }
  );

  it.each(['cursor', 'codex-cloud', 'in-memory', 'macro-inmem'])(
    'keeps a %s session off any machine',
    (harness) => {
      expect(sessionRunsOnMachine({ botId: PERSONA, harness })).toBe(false);
    }
  );

  it.each([MACRO_CODER_BOT_ID, CURSOR_BOT_ID, CODEX_BOT_ID, MACRO_NEW_BOT_ID])(
    'ignores the slug of fixed bot %s',
    (botId) => {
      expect(sessionRunsOnMachine({ botId, harness: 'opencode' })).toBe(false);
    }
  );
});
