import{V as e,et as t}from"./cream-preview-DQYBd2LR.js";function n(t){let n={a:`a`,h2:`h2`,li:`li`,p:`p`,strong:`strong`,ul:`ul`,...t.components};return[e(n.p,{get children(){return[`Macro has the full company surface: email, team chat, docs, tasks, and calls. The `,e(n.a,{href:`/docs/concepts/mentions`,children:`Company graph`}),` connects that work. The event system lets agents act when something changes in it.`]}}),`
`,e(n.p,{children:`An email can start a task. A message can start an agent. A finished call can start the follow-up. The trigger and the work it starts live in the same workspace.`}),`
`,e(n.h2,{id:`start-with-an-event`,children:`Start with an event`}),`
`,e(n.p,{get children(){return[`Create a `,e(n.a,{href:`/routines#guide-creating-a-routine`,children:`routine`}),`, give the agent instructions, and choose `,e(n.strong,{children:`Add trigger`}),`. Triggers include:`]}}),`
`,e(n.ul,{get children(){return[`
`,e(n.li,{children:`A new email arrives.`}),`
`,e(n.li,{children:`Someone sends a channel message or @mentions you.`}),`
`,e(n.li,{children:`A document is created or deleted.`}),`
`,e(n.li,{children:`A task is created, or its status, priority, or properties change.`}),`
`,e(n.li,{children:`A call starts or ends.`}),`
`]}}),`
`,e(n.p,{get children(){return[`Limit a trigger to particular items, or use the activity you can access. A routine can have several triggers; any one of them can start it. See the `,e(n.a,{href:`/routines#guide-triggers`,children:`trigger reference`}),` for the available settings.`]}}),`
`,e(n.h2,{id:`keep-the-context-and-permissions`,children:`Keep the context and permissions`}),`
`,e(n.p,{children:`A routine runs with its creator's permissions. A call-ended trigger includes the participants and transcript, so the agent can work from the conversation.`}),`
`,e(n.p,{children:`Agent and bot changes do not fire triggers. Historical email imports do not start new-email routines.`}),`
`,e(n.p,{get children(){return[`Open the routine's `,e(n.strong,{children:`Run History`}),` to see what ran and open the agent conversation.`]}})]}function r(r={}){let{wrapper:i}=r.components||{};return i?e(i,t(r,{get children(){return e(n,r)}})):n(r)}export{r as default};