export type {
  BodyOptions,
  EmailBodyInput,
  PreparedEmailBody,
} from './html';
export { prepareEmailBody, sanitizeEmailHtml } from './html';
export type { ImagePolicy } from './resource-policy';
export {
  type HtmlTree,
  isHidden,
  isQuoteContainer,
  isSignature,
  outlookHistoryIndex,
  signatureDelimiterIndex,
} from './signature';
