import '@app/index.css';
import { MessageCard } from '@app/features/email-message/components/message-card';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { initializeLexical } from '@core/component/LexicalMarkdown/init';
import { channelTheme } from '@core/component/LexicalMarkdown/theme';
import { prepareEmailBody } from '@macro-inc/email-renderer';
import { mountEmailBody } from '@macro-inc/email-renderer/browser';
import { err, ok } from 'neverthrow';
import { createSignal, onCleanup, Show } from 'solid-js';
import { render } from 'solid-js/web';
import type { TranslationCapabilities } from '../context/translation-capabilities';
import { detectSameLanguage } from '../queries/detect-language';
import {
  HtmlTranslation,
  MarkdownTranslationAction,
  MarkdownTranslationScope,
  ScopedTranslationMarkdown,
} from '../views/translation';

initializeLexical();
applyTheme('Macro Light');
document.documentElement.dataset.touchDevice = String(
  navigator.maxTouchPoints > 0
);

function Preview() {
  const endingKind = new URLSearchParams(location.search).get('ending');
  let ending = 'Merci';
  if (endingKind === 'list') ending = '- Bonjour\n- Merci';
  if (endingKind === 'heading') ending = '## Merci';
  const markdown = `Bonjour **monde** 👋 [Link](https://example.com) \`const x = 1\`\n\nBonjour, pouvez-vous vérifier le document avant notre prochaine réunion ?\n\n${ending}`;
  const [enabled, setEnabled] = createSignal(true);
  const [failed, setFailed] = createSignal(false);
  const [error, setError] = createSignal(false);
  const [emailActionMount, setEmailActionMount] = createSignal<HTMLElement>();
  const capabilities: TranslationCapabilities = {
    language: () => 'en',
    scope: () => 'fixture',
    detectLanguage: detectSameLanguage,
    translate: async (segments) =>
      failed()
        ? err({ kind: 'request' })
        : ok(
            segments.map((text) =>
              text
                .replaceAll('Bonjour', 'Hello')
                .replaceAll('monde', 'world')
                .replaceAll('Merci', 'Thanks')
            )
          ),
    onError: () => setError(true),
  };
  const host = document.createElement('div');
  host.dataset.testid = 'email-body';
  const body = prepareEmailBody({
    html: `<p>Bonjour <b>monde</b> 👋</p><p><a href="https://example.com">Merci</a></p><img alt="sample" width="24" height="24" src="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVQIHWP4z8DwHwAFgAI/ScLbtAAAAABJRU5ErkJggg=="><blockquote>Merci</blockquote>${'<p>Bonjour monde, pouvez-vous vérifier le document avant notre prochaine réunion ?</p>'.repeat(66)}<p>Bonjour monde</p>`,
  });
  const renderer = mountEmailBody(host, body, {
    theme: {
      inkL: 0.2,
      inkC: 0,
      inkH: 0,
      panelL: 0.98,
      accentL: 0.5,
      accentC: 0.15,
      accentH: 250,
    },
    adaptColors: true,
    normalizeFonts: true,
  });
  onCleanup(() => renderer.dispose());

  return (
    <main class="mx-auto max-w-2xl p-4 text-ink">
      <label>
        <input
          type="checkbox"
          checked={enabled()}
          onChange={(e) => setEnabled(e.currentTarget.checked)}
        />{' '}
        Translation enabled
      </label>
      <label class="ml-4">
        <input
          type="checkbox"
          checked={failed()}
          onChange={(e) => setFailed(e.currentTarget.checked)}
        />{' '}
        Fail requests
      </label>
      <Show when={error()}>
        <p role="alert">Translation failed; original restored</p>
      </Show>
      <h1 class="text-lg my-4">Channel message</h1>
      <section data-testid="channel" class="text-base">
        <StaticMarkdownContext theme={channelTheme}>
          <Show when={enabled()} fallback={<p>Bonjour monde</p>}>
            <MarkdownTranslationScope
              surface="channel"
              capabilities={capabilities}
            >
              <div
                data-testid="timestamp"
                class="flex items-center gap-1 text-xs"
              >
                <time>12:30</time>
                <MarkdownTranslationAction />
              </div>
              <ScopedTranslationMarkdown
                markdown={markdown}
                theme={channelTheme}
                target="internal"
              />
            </MarkdownTranslationScope>
          </Show>
        </StaticMarkdownContext>
      </section>
      <h2 class="text-lg my-4">Email message</h2>
      <section data-testid="email">
        <MessageCard
          messageId="fixture-email"
          isSelected={false}
          allowHover
          isTouch={navigator.maxTouchPoints > 0}
        >
          <div
            data-testid="email-actions"
            class="flex items-center justify-end gap-1"
          >
            <span ref={setEmailActionMount} class="contents" />
            <span>Reply</span>
          </div>
          <div>
            <Show when={enabled()}>
              <HtmlTranslation
                root={() => host.shadowRoot ?? undefined}
                capabilities={capabilities}
                controlMount={emailActionMount}
              />
            </Show>
            {host}
          </div>
        </MessageCard>
      </section>
    </main>
  );
}

render(() => <Preview />, document.getElementById('root')!);
