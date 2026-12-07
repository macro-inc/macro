import { createContext } from 'solid-js';

/**
 * Where rendered markdown loads remote images from, for a surface whose
 * images need its own access, such as a pull request's GitHub attachments.
 * Given an image's markdown URL, returns the URL to put on its `<img>`. Under
 * it, an image that fails to load shows as a link to its markdown URL.
 */
export const MarkdownImageSourceContext =
  createContext<(src: string) => string>();
