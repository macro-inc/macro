import type { ComponentProps, JSX, ParentProps } from 'solid-js';
import { DesktopComposerFields } from '../../components/composer/desktop/DesktopComposerFields';
import type { ComposerDescription } from '../../components/composer/parts/ComposerDescription';

export interface DesktopComposerProps {
  titleIcon?: JSX.Element;
  options?: JSX.Element;
  saveError?: string;
  resolveAppLink?: ComponentProps<typeof ComposerDescription>['resolveAppLink'];
}

/** Standalone desktop composition uses the same session-scoped rows as the anchored card. */
export function DesktopComposer(props: ParentProps<DesktopComposerProps>) {
  return (
    <DesktopComposerFields
      saveError={props.saveError}
      resolveAppLink={props.resolveAppLink}
    >
      {props.children}
    </DesktopComposerFields>
  );
}
