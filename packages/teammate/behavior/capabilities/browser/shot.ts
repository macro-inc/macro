/**
 * Screenshots: of the current tab, a region or an element of it, or the
 * whole screen. Whatever is taken, a field that holds a secret is blacked
 * out first: a password, a card's number, date or code, a one-time code,
 * a payment provider's card frame, and any field the agent pasted a vault
 * value into or read one from (marked `secretMark`). Pure: the session and
 * the context do the IO.
 */

/** What a screenshot shows. */
export type ShotArea =
  /** The current tab (all of it with `fullPage`). */
  | { readonly kind: 'page'; readonly fullPage?: boolean }
  /** A rectangle of the current tab, in CSS pixels from its top left. */
  | {
      readonly kind: 'region';
      readonly x: number;
      readonly y: number;
      readonly width: number;
      readonly height: number;
    }
  /** The whole screen: every window on it, as a person watching would see it. */
  | { readonly kind: 'screen' };

/** What a screenshot step saw, beside its file: for the result and its span. */
export type Shot = {
  readonly width: number;
  readonly height: number;
  readonly bytes: number;
  /** How many secret fields were blacked out. */
  readonly masked: number;
};

/** The attribute the session puts on a field it pasted a vault value into, or read one from. */
export const secretMark = 'data-teammate-secret';

/**
 * Every field that may hold a secret. Card fields go by `autocomplete`, and
 * by name for forms that set none; a payment provider's fields are in a
 * frame of their own, which is blacked out whole.
 */
export const secretFields: readonly string[] = [
  `[${secretMark}]`,
  'input[type="password" i]',
  'input[autocomplete*="password" i]',
  'input[autocomplete*="one-time-code" i]',
  'input[autocomplete*="cc-" i]',
  'input[name*="card" i]',
  'input[name*="cvc" i]',
  'input[name*="cvv" i]',
  'input[id*="cardnumber" i]',
  'input[id*="cvc" i]',
  'input[id*="cvv" i]',
  'iframe[name^="__privateStripeFrame"]',
  'iframe[src*="stripe.com" i]',
  'iframe[src*="braintree" i]',
  'iframe[src*="adyen" i]',
  'iframe[src*="checkout.com" i]',
  'iframe[title*="card" i]',
  'iframe[title*="payment" i]',
];

/**
 * The fields that take a payment card: a form holding one takes payment
 * (`danger.ts`). A subset of `secretFields`.
 */
export const cardFields: readonly string[] = secretFields.filter((field) =>
  /cc-|card|cvc|cvv|stripe|braintree|adyen|checkout\.com|payment/.test(field)
);

/** One selector for all of them. */
export const secretSelector = secretFields.join(', ');

/** What a mask is painted with. */
export const maskColor = '#000000';

/**
 * The style a screen capture puts on the page while it is taken, since the
 * screen is read from the display, not the page: every secret field black.
 */
export const maskStyle = `${secretSelector} { filter: brightness(0) !important; }`;

/**
 * A single frame of the X display `display` as a PNG at `file`, at the
 * display's own size (x11grab takes the whole screen when no size is given).
 */
export const screenArgv = (
  ffmpeg: string,
  display: string,
  file: string
): readonly string[] => [
  ffmpeg,
  '-hide_banner',
  '-loglevel',
  'error',
  '-nostdin',
  '-f',
  'x11grab',
  '-i',
  display,
  '-frames:v',
  '1',
  '-y',
  file,
];

const pngSignature = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

/** A PNG's size, from its header (the IHDR chunk always comes first). */
export const pngSize = (
  bytes: Uint8Array
): { readonly width: number; readonly height: number } => {
  if (
    bytes.length < 24 ||
    pngSignature.some((byte, index) => bytes[index] !== byte)
  )
    throw new Error('the screenshot is not a PNG');
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  return { width: view.getUint32(16), height: view.getUint32(20) };
};

/** Why a region can't be taken, or undefined. */
export const invalidArea = (area: ShotArea): string | undefined => {
  if (area.kind !== 'region') return undefined;
  const { x, y, width, height } = area;
  if (![x, y].every((value) => Number.isFinite(value) && value >= 0))
    return 'region: x and y must be 0 or more';
  if (![width, height].every((value) => Number.isFinite(value) && value > 0))
    return 'region: width and height must be more than 0';
  return undefined;
};
