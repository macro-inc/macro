import MacroIcon from '@icon/macro-logo.svg';
import MacroWireframeIcon from '@icon/macro-logo-wireframe.svg';
import { createSignal, type JSX, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';

const MARK_CLASS =
  'greeting-mark col-start-1 row-start-1 size-9 overflow-visible opacity-0 scale-95 transition-[opacity,scale] duration-300 ease-[cubic-bezier(0.22,1,0.36,1)] data-[active=true]:opacity-100 data-[active=true]:scale-100 motion-reduce:transition-none';

/** The shared brand treatment for empty conversation greetings. */
export function ComposerGreeting(props: {
  as?: 'h1' | 'h2';
  wireframe?: boolean;
  /** A team icon shown in place of the Macro mark; the mark returns if it fails to load. */
  iconUrl?: string;
  children: JSX.Element;
}) {
  const [failedIconUrl, setFailedIconUrl] = createSignal<string>();
  const iconUrl = () =>
    props.iconUrl && props.iconUrl !== failedIconUrl()
      ? props.iconUrl
      : undefined;

  return (
    <Dynamic
      component={props.as ?? 'h2'}
      class="m-0 flex items-center justify-center gap-3 font-[Roboto_Slab_Variable] text-[28px] font-[315] light-mode:font-[390] leading-[1.2] tracking-[-0.025em] text-ink light-mode:text-ink/80"
    >
      <span class="grid size-9 shrink-0" aria-hidden="true">
        <Show
          when={iconUrl()}
          fallback={
            <>
              <MacroIcon data-active={!props.wireframe} class={MARK_CLASS} />
              <MacroWireframeIcon
                data-active={!!props.wireframe}
                class={MARK_CLASS}
              />
            </>
          }
        >
          {(url) => (
            <img
              src={url()}
              alt=""
              data-active
              class={`${MARK_CLASS} rounded-lg object-cover`}
              onError={() => setFailedIconUrl(url())}
            />
          )}
        </Show>
      </span>
      <span class="min-w-0 text-balance">{props.children}</span>
    </Dynamic>
  );
}
