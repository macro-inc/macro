import {
  DEFAULT_LANGUAGE,
  type Language,
  nativeLanguageName,
  t,
} from '@app/lib/i18n';
import { Tabs } from '@ui';

/** The visitor's own language and English, each named in itself. */
export function BookingLanguageSwitch(props: {
  own: Language;
  value: Language;
  onChange: (language: Language) => void;
}) {
  return (
    <Tabs
      aria-label={t('bookingPage.language')}
      variant="ink"
      size="sm"
      options={[
        { value: props.own, label: nativeLanguageName(props.own) },
        {
          value: DEFAULT_LANGUAGE,
          label: nativeLanguageName(DEFAULT_LANGUAGE),
        },
      ]}
      value={props.value}
      onChange={props.onChange}
    />
  );
}
