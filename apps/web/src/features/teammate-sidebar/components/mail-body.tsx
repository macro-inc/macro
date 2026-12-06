import { t } from '@app/lib/i18n';
import { interceptMailtoLinks } from '@core/util/interceptMailtoLinks';
import DotsThreeIcon from '@icon/system/regular/dots-three.svg';
import { mountEmailBody } from '@macro-inc/email-renderer/browser';
import { Button } from '@ui';
import {
  createMemo,
  createSignal,
  Match,
  onCleanup,
  Show,
  Switch,
} from 'solid-js';
import { createEmailTheme } from '../../email-message/theme';
import {
  type MailBodyContent,
  prepareMailBody,
  removeInlineImages,
} from '../core/mail-body';

/**
 * One message's body: its HTML through the email renderer (sanitized, in a
 * shadow root, remote images blocked, the quote and signature folded), or
 * its plain text when it has no HTML. Knows nothing of where the mail came
 * from.
 */
export function MailBody(props: { body: MailBodyContent }) {
  const theme = createEmailTheme();
  const [showQuoted, setShowQuoted] = createSignal(false);
  const prepared = createMemo(() => prepareMailBody(props.body, showQuoted()));

  // A new host per prepared body, as the email view does; the renderer owns
  // its shadow root and is disposed with it.
  const host = createMemo(() => {
    const body = prepared();
    if (!body) return;
    const element = document.createElement('div');
    // Pane width, so wide designed mail scrolls inside the renderer.
    element.style.minWidth = '0';
    element.style.width = '100%';
    const renderer = mountEmailBody(element, body, {
      theme: theme(),
      // Designed mail (a layout table) keeps its own colors on white.
      adaptColors: !body.hasTable,
      normalizeFonts: false,
      expanded: true,
      prepareLinks: interceptMailtoLinks,
      resolveImages: async (root) => removeInlineImages(root),
    });
    onCleanup(() => renderer.dispose());
    return element;
  });

  return (
    <Switch>
      <Match when={host()}>
        {(element) => (
          <div data-teammate-mail-body class="flex min-w-0 flex-col">
            {element()}
            <Show when={!showQuoted() && prepared()?.hasHiddenContent}>
              <div class="mt-1.5">
                <Button
                  aria-label={t('teammateSidebar.mailShowQuoted')}
                  tooltip={t('teammateSidebar.mailShowQuoted')}
                  variant="ghost"
                  size="icon-sm"
                  class="text-ink-extra-muted hover:text-ink-muted"
                  onClick={() => setShowQuoted(true)}
                >
                  <DotsThreeIcon class="size-3.5 shrink-0 pointer-events-none touch:size-6" />
                </Button>
              </div>
            </Show>
          </div>
        )}
      </Match>
      <Match when={true}>
        <p
          data-teammate-mail-body
          class="whitespace-pre-wrap wrap-anywhere text-sm text-ink"
        >
          {props.body.text ?? ''}
        </p>
      </Match>
    </Switch>
  );
}
