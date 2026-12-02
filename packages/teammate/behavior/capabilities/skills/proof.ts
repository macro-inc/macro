/**
 * Proof read from the page, never from a model: whether a `Proof` holds on
 * a page as the browser returned it.
 */
import type { Stepped } from '../browser/browse.ts';
import type { Proof } from './kit.ts';
import type { Evidence } from './outcome.ts';

/** What the page shows: its snapshot, or its text when that is all there is. */
const shown = (page: Stepped): string =>
  `${page.title}\n${page.snapshot ?? ''}\n${page.text ?? ''}`.toLowerCase();

/** The snapshot's text fields by their accessible names, lowercased: never what is typed in them. */
const fieldNames = (page: Stepped): readonly string[] =>
  (page.snapshot ?? '').split('\n').flatMap((line) => {
    const named = /\btextbox\s+"([^"]*)"/i.exec(line);
    return named?.[1] === undefined ? [] : [named[1].toLowerCase()];
  });

/** Whether the page's whole snapshot is here: what something's absence is judged on. */
const whole = (page: Stepped): boolean =>
  page.snapshot !== undefined && page.fullSnapshot === undefined;

/** The parts of `proof` that don't hold on `page`, in plain words; empty when it all holds. */
export const unproven = (proof: Proof, page: Stepped): readonly string[] => {
  const url = page.url.toLowerCase();
  const text = shown(page);
  const has = (part: string) => part.toLowerCase();
  const absent = [
    ...(proof.hides === undefined ? [] : [`"${proof.hides}"`]),
    ...(proof.noFields ?? []).map((field) => `a "${field}" field`),
  ];
  // Something's absence can't be proven on part of a page, or on none.
  if (absent.length > 0 && !whole(page))
    return [
      `the whole page wasn't seen, so it isn't shown that ${absent.join(' and ')} is gone`,
    ];
  return [
    ...(proof.urlIncludes !== undefined && !url.includes(has(proof.urlIncludes))
      ? [`the address doesn't contain "${proof.urlIncludes}"`]
      : []),
    ...(proof.urlExcludes !== undefined && url.includes(has(proof.urlExcludes))
      ? [`the address still contains "${proof.urlExcludes}"`]
      : []),
    ...(proof.shows !== undefined && !text.includes(has(proof.shows))
      ? [`the page doesn't show "${proof.shows}"`]
      : []),
    ...(proof.hides !== undefined && text.includes(has(proof.hides))
      ? [`the page still shows "${proof.hides}"`]
      : []),
    ...(proof.noFields ?? []).flatMap((field) =>
      fieldNames(page).some((name) => name.includes(has(field)))
        ? [`the page still has a "${field}" field`]
        : []
    ),
  ];
};

/** A page as evidence: where it was, never what it said. */
export const evidenceOf = (page: Stepped, note?: string): Evidence => ({
  url: page.url,
  title: page.title,
  ...(note === undefined ? {} : { note }),
});
