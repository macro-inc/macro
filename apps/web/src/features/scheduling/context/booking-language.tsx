import type { Language } from '@app/lib/i18n';
import {
  type Accessor,
  createContext,
  type ParentProps,
  useContext,
} from 'solid-js';

/** The language the public booking pages speak, which a visitor can switch. */
export type BookingLanguage = {
  /** The visitor's own language, unless it is English: the switch's other side. */
  own: Accessor<Language | undefined>;
  /** The language the pages are shown in: the visitor's own, or English. */
  shown: Accessor<Language>;
  choose: (language: Language) => void;
};

const BookingLanguageContext = createContext<BookingLanguage>();

export function BookingLanguageProvider(
  props: ParentProps<{ value: BookingLanguage }>
) {
  return (
    <BookingLanguageContext.Provider value={props.value}>
      {props.children}
    </BookingLanguageContext.Provider>
  );
}

export function useBookingLanguage(): BookingLanguage {
  const language = useContext(BookingLanguageContext);
  if (!language)
    throw new Error('useBookingLanguage needs a BookingLanguageProvider');
  return language;
}
