import { t } from '@app/lib/i18n';
import type { TextColor } from '@macro-inc/lexical-core';
import type { TextColorChoice } from './textColor';

const COLOR_NAMES: Record<TextColor, () => string> = {
  gray: () => t('markdownEditor.colorGray'),
  brown: () => t('markdownEditor.colorBrown'),
  orange: () => t('markdownEditor.colorOrange'),
  yellow: () => t('markdownEditor.colorYellow'),
  green: () => t('markdownEditor.colorGreen'),
  blue: () => t('markdownEditor.colorBlue'),
  purple: () => t('markdownEditor.colorPurple'),
  pink: () => t('markdownEditor.colorPink'),
  red: () => t('markdownEditor.colorRed'),
};

/** "Red" for red text, "Red background" for a red background. */
export function textColorLabel({ kind, color }: TextColorChoice): string {
  const name = color ? COLOR_NAMES[color]() : t('markdownEditor.defaultColor');
  if (kind === 'text') return name;
  return t('markdownEditor.colorBackground', { color: name });
}
