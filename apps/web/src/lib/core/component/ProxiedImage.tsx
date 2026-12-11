import { displayImageUrl, isImageProxyUrl } from '@core/util/imageProxy';
import { createNativeImageSrc } from '@core/util/nativeImageSrc';
import { cn } from '@ui/utils/classname';
import { type JSX, Show, splitProps } from 'solid-js';

type ProxiedImageProps = Omit<
  JSX.ImgHTMLAttributes<HTMLImageElement>,
  'src' | 'crossOrigin' | 'crossorigin' | 'onError' | 'on:error' | 'class'
> & {
  /** The image's own URL: a remote one, or one of our static files. */
  src: string;
  /** Called when the image cannot be shown. */
  onError: () => void;
  class?: string;
};

/**
 * An `<img>` for a remote image, such as a link's favicon or a company logo,
 * loaded through the image proxy (COEP blocks most hosts directly); our own
 * static files load as they are. The proxy serves only a signed-in user, so
 * its request carries the session: the cookie on the web, the native session
 * in the apps. Until a native fetch finishes, an empty box of the same size
 * stands in.
 */
export function ProxiedImage(props: ProxiedImageProps) {
  const [local, rest] = splitProps(props, ['src', 'onError', 'class']);
  const shown = createNativeImageSrc(() => displayImageUrl(local.src), {
    onError: () => local.onError(),
  });

  return (
    <Show
      when={shown()}
      fallback={<span class={cn('inline-block', local.class)} />}
    >
      {(src) => (
        <img
          {...rest}
          src={src()}
          class={local.class}
          crossorigin={isImageProxyUrl(src()) ? 'use-credentials' : 'anonymous'}
          onError={() => local.onError()}
        />
      )}
    </Show>
  );
}
