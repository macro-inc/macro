/*
 * Desktop page geometry shared by the loaded page and its route skeleton, so
 * content lands where the skeleton stood. Keep this module free of imports:
 * the route skeleton is part of the startup bundle.
 */

/** The page's centered width, for the header band, tab bar and content. */
export const PR_PAGE_WIDTH_CLASS =
  'relative mx-auto w-full @min-[1441px]/pr-page:max-w-344';

/** Title and metadata above the tabs. */
export const PR_HEADER_BAND_CLASS =
  'relative flex flex-col gap-4 px-6 pb-3 pt-5 @max-[719px]/pr-page:px-4 @min-[720px]/pr-page:pt-6 @min-[1224px]/pr-page:pt-7 @min-[1441px]/pr-page:pt-8';

/** The tab bar's frame: a fixed 48px row. */
export const PR_TABS_BAR_CLASS = 'relative box-border h-12';

/** The tab bar's content width, inside its frame. */
export const PR_TABS_WIDTH_CLASS =
  'relative mx-auto h-full w-full px-6 @max-[719px]/pr-page:px-4 @min-[1441px]/pr-page:max-w-344';

/** The tab bar's row, aligned with the title text. */
export const PR_TABS_ROW_CLASS =
  'relative flex h-full items-center gap-2 @min-[720px]/pr-page:pl-8.5 @max-[599px]/pr-page:gap-1';

/** Space between the tab bar and the content. */
export const PR_TABS_GAP_CLASS =
  'h-0 not-touch:@min-[720px]/pr-page:h-1 not-touch:@min-[1224px]/pr-page:h-2 not-touch:@min-[1441px]/pr-page:h-3';

/** The Overview reading column, beside the docked details. */
export const PR_MAIN_COLUMN_CLASS =
  'min-w-0 flex-1 px-4 pb-24 @min-[720px]/pr-page:pl-14.5 @min-[720px]/pr-page:pr-6';
