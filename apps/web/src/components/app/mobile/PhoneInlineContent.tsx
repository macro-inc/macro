import type { ParentProps } from 'solid-js';

export function PhoneInlineContent(props: ParentProps<{ id?: string }>) {
  return (
    <div id={props.id} class="pb-2 pl-[42px] pr-3">
      {props.children}
    </div>
  );
}
