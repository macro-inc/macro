import Check from '@icon/system/regular/check.svg';
import Clipboard from '@icon/system/regular/clipboard.svg';
import { createSignal, For, onCleanup, Show } from 'solid-js';

type TokenKind = 'comment' | 'string' | 'keyword' | 'call' | 'type' | 'plain';

const KEYWORDS = new Set([
  'import',
  'from',
  'const',
  'await',
  'for',
  'of',
  'new',
  'export',
  'break',
]);

const TOKEN =
  /(\/\/[^\n]*)|('[^'\n]*'|`[^`\n]*`)|([A-Za-z_$][\w$]*)(?=\s*\()|([A-Za-z_$][\w$]*)|(\s+|[^\sA-Za-z_$'`/]+|[\s\S])/g;

/** Splits a short TypeScript or shell snippet into colored spans. */
export function tokenize(source: string): { kind: TokenKind; text: string }[] {
  const tokens: { kind: TokenKind; text: string }[] = [];
  for (const match of source.matchAll(TOKEN)) {
    const [text, comment, string, call, word] = match;
    const kind: TokenKind = comment
      ? 'comment'
      : string
        ? 'string'
        : call
          ? 'call'
          : word && KEYWORDS.has(word)
            ? 'keyword'
            : word && /^[A-Z]/.test(word)
              ? 'type'
              : 'plain';
    const last = tokens.at(-1);
    if (last && last.kind === kind && kind === 'plain') last.text += text;
    else tokens.push({ kind, text });
  }
  return tokens;
}

/** Copies text and shows "Copied" for two seconds. */
function createCopy() {
  const [copied, setCopied] = createSignal(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(timer));
  const copy = async (value: string) => {
    try {
      if (!navigator.clipboard) return;
      await navigator.clipboard.writeText(value);
    } catch {
      return;
    }
    setCopied(true);
    clearTimeout(timer);
    timer = setTimeout(() => setCopied(false), 2000);
  };
  return { copied, copy };
}

export function SdkCopyButton(props: { value: string; label?: string }) {
  const { copied, copy } = createCopy();
  return (
    <button
      type="button"
      class="sdk-copy"
      data-copied={copied() ? 'true' : undefined}
      aria-label={copied() ? 'Copied' : (props.label ?? 'Copy code')}
      onClick={() => copy(props.value)}
    >
      <Show when={copied()} fallback={<Clipboard aria-hidden="true" />}>
        <Check aria-hidden="true" />
      </Show>
    </button>
  );
}

/** A code window: file name, copy button, and highlighted source. */
export function SdkCode(props: { file: string; code: string }) {
  return (
    <div class="sdk-code">
      <div class="sdk-code-bar">
        <span class="sdk-code-dots" aria-hidden="true">
          <i />
          <i />
          <i />
        </span>
        <span class="sdk-code-file">{props.file}</span>
        <SdkCopyButton value={props.code} />
      </div>
      <pre class="sdk-code-body">
        <code>
          <For each={tokenize(props.code)}>
            {(token) =>
              token.kind === 'plain' ? (
                token.text
              ) : (
                <span class={`sdk-tok-${token.kind}`}>{token.text}</span>
              )
            }
          </For>
        </code>
      </pre>
    </div>
  );
}

/** One-line install command with a copy button. */
export function SdkInstall(props: { command: string }) {
  return (
    <div class="sdk-install">
      <span class="sdk-install-prompt" aria-hidden="true">
        $
      </span>
      <code>{props.command}</code>
      <SdkCopyButton value={props.command} label={`Copy ${props.command}`} />
    </div>
  );
}
