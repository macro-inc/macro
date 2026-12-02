import { CURSOR_BOT_PRINCIPAL_ID } from '@core/constant/cursorAgent';
import { createEditor } from 'lexical';
import { expect, it, vi } from 'vitest';
import { INSERT_USER_MENTION_COMMAND } from '../plugins/mentions';
import { handleUserMention } from './mentionsUtils';

it('inserts Grok Build as @build', async () => {
  const editor = createEditor();
  const dispatch = vi.spyOn(editor, 'dispatchCommand');

  await handleUserMention(
    { id: CURSOR_BOT_PRINCIPAL_ID, name: 'Grok Build', email: 'Grok Build' },
    { editor, blockName: 'channel' }
  );

  expect(dispatch).toHaveBeenCalledWith(
    INSERT_USER_MENTION_COMMAND,
    expect.objectContaining({
      userId: CURSOR_BOT_PRINCIPAL_ID,
      displayName: 'build',
    })
  );
});
