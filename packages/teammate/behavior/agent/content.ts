/**
 * What a capability script's result shows the model. A script's result is
 * JSON, but a capability can return an image (`shownImage`): the brain lifts
 * each one out of the JSON and puts it after it as image content, which the
 * model sees. The blocks are `{ type, data, mimeType }`, the shape of both an
 * MCP tool result (Claude Code) and pi-ai's `ImageContent` (a Pi brain), so
 * any brain hands `toolContent` its tool's result. Pure.
 */
import type { Executed } from '@macro-inc/muppet/core/code';

/** The media types every brain's model can see. */
export const viewableImageTypes = [
  'image/png',
  'image/jpeg',
  'image/gif',
  'image/webp',
] as const;
export type ViewableImageType = (typeof viewableImageTypes)[number];

/** An image a capability returns for the model to see, its bytes in base64. */
export type ShownImage = {
  readonly shownImage: {
    readonly mimeType: ViewableImageType;
    readonly data: string;
  };
};

export const showImage = (
  mimeType: ViewableImageType,
  bytes: Uint8Array
): ShownImage => ({
  shownImage: { mimeType, data: Buffer.from(bytes).toString('base64') },
});

export type ToolContent =
  | { readonly type: 'text'; readonly text: string }
  | {
      readonly type: 'image';
      readonly data: string;
      readonly mimeType: ViewableImageType;
    };

/** At most this many images, and this much base64, in one result: the rest are named, not shown. */
export const imageLimits = { count: 4, base64Chars: 20 * 1024 * 1024 };

const isShownImage = (value: unknown): value is ShownImage => {
  if (typeof value !== 'object' || value === null || !('shownImage' in value))
    return false;
  const image: unknown = value.shownImage;
  return (
    typeof image === 'object' &&
    image !== null &&
    'mimeType' in image &&
    'data' in image &&
    typeof image.data === 'string' &&
    viewableImageTypes.some((type) => type === image.mimeType)
  );
};

/** A script run's result with its images lifted out: the JSON-able result, and the image blocks to put after it. */
export type Lifted = {
  readonly result: Executed;
  readonly images: readonly ImageBlock[];
};

type ImageBlock = Extract<ToolContent, { readonly type: 'image' }>;

/**
 * A script run's result with each image in it replaced by `{ image: n }`
 * (the n-th image block after the JSON, from 1) or, past the limits, by
 * `{ image: "not shown: ..." }`, and the images themselves. A failed run
 * is returned as it is.
 */
export const liftImages = (
  executed: Executed,
  limits = imageLimits
): Lifted => {
  if (executed.kind === 'failed') return { result: executed, images: [] };
  const images: ImageBlock[] = [];
  let chars = 0;
  const lift = (value: unknown): unknown => {
    if (isShownImage(value)) {
      const { mimeType, data } = value.shownImage;
      const refused = unshowable(value.shownImage, limits);
      if (refused !== undefined) return { image: `not shown: ${refused}` };
      if (images.length >= limits.count)
        return {
          image: `not shown: a result shows at most ${limits.count} images`,
        };
      if (chars + data.length > limits.base64Chars)
        return { image: 'not shown: the result had too much image data' };
      chars += data.length;
      images.push({ type: 'image', data, mimeType });
      return { image: images.length };
    }
    if (Array.isArray(value)) return value.map(lift);
    if (typeof value === 'object' && value !== null)
      return Object.fromEntries(
        Object.entries(value).map(([key, field]) => [key, lift(field)])
      );
    return value;
  };
  return { result: { ...executed, output: lift(executed.output) }, images };
};

/**
 * The tool result for a script run: its JSON (`text`, which the caller may
 * have masked), then the images it showed.
 */
export const toolContent = (
  executed: Executed,
  limits = imageLimits,
  text: (result: Executed) => string = (result) => JSON.stringify(result)
): readonly ToolContent[] => {
  const { result, images } = liftImages(executed, limits);
  return [{ type: 'text', text: text(result) }, ...images];
};
