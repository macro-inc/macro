import SparkleIcon from '@icon/system/regular/sparkle.svg';
import ClaudeIcon from '@icon/wide-claude.svg';
import GoogleIcon from '@phosphor-fill/google-logo-fill.svg';
import { type Component, type JSX, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import DeepSeekIcon from '../assets/deepseek.svg';
import KimiIcon from '../assets/kimi.svg';
import MuseIcon from '../assets/muse.svg';
import OpenAiIcon from '../assets/openai.svg';

export type Provider =
  | 'anthropic'
  | 'openai'
  | 'google'
  | 'kimi'
  | 'deepseek'
  | 'muse';

/** Accept both routed model ids and the bare ids reported by agent runtimes. */
export function modelProvider(
  model: string | null | undefined
): Provider | undefined {
  const id = model?.trim().toLowerCase();
  if (!id) return undefined;
  const slug = id.replace(/^[\w.-]+\//, '');
  if (slug.startsWith('kimi') || slug.includes('kimi-k')) return 'kimi';
  if (slug.startsWith('deepseek') || slug.includes('deepseek'))
    return 'deepseek';
  if (slug.startsWith('muse')) return 'muse';
  if (
    id.startsWith('anthropic/') ||
    /^(claude|sonnet|opus|haiku)(-|$)/.test(slug)
  )
    return 'anthropic';
  if (
    id.startsWith('openai/') ||
    /^(gpt-|chatgpt-|codex|o[134](?:-|$))/.test(slug)
  )
    return 'openai';
  if (id.startsWith('google/') || slug.startsWith('gemini')) return 'google';
  return undefined;
}

const icons: Record<
  Provider,
  Component<JSX.SvgSVGAttributes<SVGSVGElement>>
> = {
  anthropic: ClaudeIcon,
  openai: OpenAiIcon,
  google: GoogleIcon,
  kimi: KimiIcon,
  deepseek: DeepSeekIcon,
  muse: MuseIcon,
};

/** A provider's logo, drawn in the current text color. */
export function providerLogo(
  provider: Provider
): Component<JSX.SvgSVGAttributes<SVGSVGElement>> {
  return icons[provider];
}

/** Unknown/loading providers reserve space instead of showing a misleading logo. */
export function ProviderIcon(props: {
  model?: string | null;
  class?: string;
  animate?: boolean;
}) {
  const provider = () => modelProvider(props.model);
  return (
    <span
      class={`inline-flex shrink-0 ${props.class ?? ''}`}
      classList={{ 'motion-safe:animate-pulse': props.animate }}
      data-ai-provider={provider()}
    >
      <Show when={provider()}>
        {(name) => <Dynamic component={icons[name()]} class="size-full" />}
      </Show>
    </span>
  );
}

/**
 * The logo to show beside a model's name in a picker: its provider's, or a
 * neutral sparkle for a model whose provider the id does not give away.
 */
export function ModelIcon(props: { model?: string | null; class?: string }) {
  const sizing = () => props.class ?? 'size-4';
  return (
    <Show
      when={modelProvider(props.model)}
      fallback={<SparkleIcon class={`shrink-0 ${sizing()}`} />}
    >
      <ProviderIcon model={props.model} class={sizing()} />
    </Show>
  );
}
