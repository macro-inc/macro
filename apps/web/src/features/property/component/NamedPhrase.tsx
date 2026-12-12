import type { JSX } from 'solid-js';

const SLOT = '\u0000';

/**
 * A translated phrase with a name styled inside it, in the language's own
 * word order: `phrase` is called with a placeholder where `name` goes.
 */
export function NamedPhrase(props: {
  phrase: (name: string) => string;
  name: JSX.Element;
}) {
  const parts = () => {
    const [before = '', after = ''] = props.phrase(SLOT).split(SLOT);
    return { before, after };
  };
  return (
    <>
      {parts().before}
      {props.name}
      {parts().after}
    </>
  );
}
