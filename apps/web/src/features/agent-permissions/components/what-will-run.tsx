import { t } from '@app/lib/i18n';
import { Card } from '@ui';
import { Show } from 'solid-js';
import type { MethodInfo } from '../core/model';
import { MethodList } from './method-list';

/**
 * Exactly what a held program would run: the SDK methods it asks for, then
 * the module and the SDK program in full. Long lines wrap, since the person
 * approves all of it.
 */
export function WhatWillRun(props: {
  methods: readonly MethodInfo[];
  sdk: string;
  module?: string;
}) {
  return (
    <div class="flex min-w-0 flex-col gap-2" data-what-will-run>
      <Show when={props.methods.length > 0}>
        <PartLabel>{t('agentPermissionsChat.methodsAsked')}</PartLabel>
        <MethodList methods={props.methods} />
      </Show>
      <Show when={props.module}>
        {(module) => (
          <>
            <PartLabel>{t('agentPermissionsChat.module')}</PartLabel>
            <Code text={module()} />
          </>
        )}
      </Show>
      <PartLabel>{t('agentPermissionsChat.sdkProgram')}</PartLabel>
      <Code text={props.sdk} />
    </div>
  );
}

function PartLabel(props: { children: string }) {
  return <p class="text-xs font-medium text-ink-muted">{props.children}</p>;
}

function Code(props: { text: string }) {
  return (
    <Card variant="filled" offset={1} class="max-h-60 overflow-y-auto">
      <pre class="p-3 font-mono text-xs leading-5 whitespace-pre-wrap text-ink-muted [overflow-wrap:anywhere]">
        {props.text}
      </pre>
    </Card>
  );
}
