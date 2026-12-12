import { deepEqual } from '@core/util/compareUtils';
import { prepareEmailBody } from '@macro-inc/email-renderer';
import { mountEmailBody } from '@macro-inc/email-renderer/browser';
import {
  type Accessor,
  createEffect,
  createMemo,
  onCleanup,
  untrack,
} from 'solid-js';
import type { EmailRenderingContextValue } from '../context/email-rendering-context';
import type { EmailMessage } from '../core/email-message';
import { type OpenInlineImage, openInlineImages } from './open-inline-images';

export interface EmailMessageBodyProps {
  message: EmailMessage;
  isPersonal: boolean;
  isBodyExpanded: Accessor<boolean>;
  setExpandedMessageBody: (id: string) => void;
  setFocusedMessageId: (messageId: string | undefined) => void;
  showFullContent?: boolean;
  isFocused: boolean;
  /** Load Macro read-receipt pixels, so viewing this copy counts as an open. */
  showReadReceiptPixel?: boolean;
  /** Quoted history and, for a Macro body, the full HTML it was made from. */
  showFullHTML: Accessor<boolean>;
  setShowFullHTML: (shown: boolean) => void;
  /** Opens an image the body shows from one of the message's attachments. */
  onOpenInlineImage?: OpenInlineImage;
}

/** Solid only translates reactive inputs and owns the renderer's lifetime. */
export function createEmailMessageBody(
  props: EmailMessageBodyProps,
  renderingContext: EmailRenderingContextValue,
  /** Sanitized HTML shown to the viewer in place of the stored body. */
  translatedHtml: Accessor<string | undefined> = () => undefined
) {
  const showFullHTML = () => props.showFullHTML();
  const pixels = renderingContext.readReceiptPixels ?? [];
  // Pixels stay hidden while ownership is unknown. Only a body that carries one
  // re-renders when it may show, so other bodies keep their image resources.
  const hiddenPixels = () => {
    const { body_html_sanitized: html, body_replyless: replyless } =
      props.message;
    const carriesPixel = pixels.some(
      (prefix) => html?.includes(prefix) || replyless?.includes(prefix)
    );
    return props.showReadReceiptPixel && carriesPixel ? [] : pixels;
  };
  // Thread refreshes replace message objects after every draft save. Only
  // changes to rendering inputs should dispose the body and its image resources.
  const content = createMemo(
    () => ({
      id: props.message.db_id,
      html: props.message.body_html_sanitized,
      replylessHtml: props.message.body_replyless,
      text: props.message.body_text,
      macro: props.message.body_macro,
      attachments: props.message.attachments,
      isPersonal: props.isPersonal,
      showFullContent: props.showFullContent,
      normalizeFonts:
        props.isPersonal &&
        !props.message.from?.email?.toLowerCase().endsWith('@macro.com'),
      hiddenPixels: hiddenPixels(),
    }),
    undefined,
    { equals: deepEqual }
  );
  const prepared = createMemo(() => {
    const images = renderingContext.images;
    const translated = translatedHtml();
    return prepareEmailBody(
      translated === undefined
        ? content()
        : { ...content(), html: translated, replylessHtml: undefined },
      {
        showQuotedContent: showFullHTML(),
        showFullContent: content().showFullContent,
        images: images && {
          ...images,
          hiddenUrlPrefixes: content().hiddenPixels,
        },
      }
    );
  });
  const rendered = createMemo(() => {
    // Preserve the app's existing Markdown paths without starting hidden HTML
    // resources behind them. Their Lexical semantics stay at the app boundary.
    if ((!showFullHTML() && content().macro) || !content().html) return;
    const body = prepared();
    const attachments = content().attachments;
    const host = document.createElement('div');
    // Keep the renderer at pane width so wide designed email reflows to it on
    // touch devices and scrolls within it elsewhere.
    host.style.minWidth = '0';
    host.style.width = '100%';
    const renderer = mountEmailBody(host, body, {
      theme: renderingContext.theme(),
      adaptColors: content().isPersonal || !body.hasTable,
      normalizeFonts: content().normalizeFonts,
      reflowWideContent: renderingContext.reflowWideContent?.() ?? false,
      expanded: untrack(props.isBodyExpanded),
      prepareLinks: renderingContext.prepareLinks,
      resolveImages: (root, lifetime) => {
        if (props.onOpenInlineImage)
          openInlineImages(
            root,
            attachments,
            (attachment, image) => props.onOpenInlineImage?.(attachment, image),
            lifetime
          );
        return renderingContext.resolveImages(root, attachments, lifetime);
      },
    });
    onCleanup(() => renderer.dispose());
    return { host, renderer };
  });
  createEffect(() => rendered()?.renderer.setExpanded(props.isBodyExpanded()));
  return {
    showFullHTML,
    setShowFullHTML: props.setShowFullHTML,
    host: () => rendered()?.host,
    hasHiddenReplyStructure: () => prepared().hasHiddenContent,
  };
}
