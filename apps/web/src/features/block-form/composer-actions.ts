/**
 * The channel composer's `/poll` and `/form` (RFC 03 §3). Only these light
 * descriptions load with every composer; picking one loads the forms code.
 */
import { t } from '@app/lib/i18n';
import type { Action } from '@core/component/LexicalMarkdown/plugins/actions/types';
import { ActionCategory } from '@core/component/LexicalMarkdown/plugins/actions/types';
import ChartBar from '@icon/system/regular/chart-bar.svg';
import ClipboardText from '@icon/system/regular/clipboard-text.svg';

/** `/poll`, for a composer that can send: the poll posts as soon as it is made. */
export function createPollAction(sendMessage: () => void): Action {
  return {
    id: 'poll',
    get name() {
      return t('slashMenu.poll');
    },
    keywords: ['poll', 'vote', 'survey', 'question'],
    category: ActionCategory.MACRO,
    icon: ChartBar,
    action: async (editor) => {
      const { openPollComposer } = await import('./form-composer-actions');
      openPollComposer(editor, sendMessage);
    },
  };
}

export const FORM_ACTION: Action = {
  id: 'form',
  get name() {
    return t('slashMenu.form');
  },
  keywords: ['form', 'questionnaire', 'survey', 'rsvp'],
  category: ActionCategory.MACRO,
  icon: ClipboardText,
  action: async (editor) => {
    const { startFormInMessage } = await import('./form-composer-actions');
    await startFormInMessage(editor);
  },
};
