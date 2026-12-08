import { createContext } from 'solid-js';

/** Where an `<img>` loads a markdown image from. */
export type MarkdownImageSource = {
  /** The URL to put on the `<img>`. */
  src: string;
  /**
   * Whether `src` authenticates by session cookie, which a cross-origin
   * request only sends with credentials.
   */
  credentials: boolean;
};

/**
 * Where rendered markdown loads remote images from, for a surface whose
 * images need its own access, such as a pull request's GitHub attachments.
 * Given an image's markdown URL, returns its source. Under it, an image whose
 * source fails falls back to the image proxy, then to a link to its markdown
 * URL.
 */
export const MarkdownImageSourceContext =
  createContext<(url: string) => MarkdownImageSource>();
