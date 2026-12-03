import { Button, type ButtonProps } from '@ui';
import { splitProps } from 'solid-js';

// The New trigger without the view shell's sidebar, whose modules overload
// the fixture's dev server.
export function ViewCreateButton(
  props: ButtonProps & { presentation?: 'sidebar' | 'toolbar'; menu?: boolean }
) {
  const [, rest] = splitProps(props, ['presentation', 'menu', 'children']);
  return (
    <Button {...rest} variant="secondary" finish="raised" size="md">
      New
    </Button>
  );
}
