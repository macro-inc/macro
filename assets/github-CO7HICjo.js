import{O as e,V as t,et as n,g as r}from"./cream-preview-DX971XbI.js";var i=e(`<kbd>shift`),a=e(`<kbd>cmd`),o=e(`<kbd>b`),s=e(`<kbd>g`),c=e(`<kbd>v`);function l(e){let n={a:`a`,blockquote:`blockquote`,h2:`h2`,h3:`h3`,li:`li`,p:`p`,strong:`strong`,ul:`ul`,...e.components};return[t(n.p,{get children(){return[`Macro integrates with GitHub so your tasks stay in sync with the code that closes them. To connect, link your GitHub account in `,t(n.strong,{children:`Settings → Integrations`}),`.`]}}),`
`,t(n.h3,{id:`guide-tasks-that-track-your-prs`,children:`Tasks that track your PRs`}),`
`,t(n.p,{get children(){return[`Create a branch for a task and Macro keeps the task's status up to date automatically: `,t(n.strong,{children:`In Progress`}),` when you create the branch, `,t(n.strong,{children:`In Review`}),` when you open the pull request, and `,t(n.strong,{children:`Completed`}),` when it merges.`]}}),`
`,t(n.blockquote,{get children(){return[`
`,t(n.p,{get children(){return[`With a task selected, press `,r(i),`+`,r(a),`+`,r(o),` to copy a branch name for it.`]}}),`
`]}}),`
`,t(n.p,{get children(){return[`The linked pull request appears directly on the task with its title, PR number, and diff size, so anyone looking at the task can jump straight to the code. It opens in Macro once Macro has synced the pull request. Syncing needs the Macro GitHub App on the repository, installed for you or your team: in `,t(n.strong,{children:`Settings → Integrations`}),`, open the GitHub menu and choose `,t(n.strong,{children:`Configure GitHub App`}),`. Until a pull request is synced, it opens on GitHub.`]}}),`
`,t(n.p,{get children(){return[`Every linked PR is also listed in the `,t(n.strong,{children:`GitHub`}),` section of the task's properties panel:`]}}),`
`,t(n.p,{get children(){return[`Pull requests are blocks like everything else in Macro: you can @mention them in channels and docs, and agents can read them for context. See `,t(n.a,{href:`/tasks#guide`,children:`Tasks`}),` for more on how tasks work.`]}}),`
`,t(n.h2,{id:`guide-reviews`,children:`Reviews`}),`
`,t(n.p,{get children(){return[`Reviews is where GitHub pull requests live in Macro. Open one to read its description and discussion, and open `,t(n.strong,{children:`Changes`}),` to see the diff. The side panel shows `,t(n.strong,{children:`Checks`}),` and `,t(n.strong,{children:`Linked work`}),`, including the task the pull request belongs to.`]}}),`
`,t(n.p,{children:`Connect your GitHub account first, as described above.`}),`
`,t(n.blockquote,{get children(){return[`
`,t(n.p,{get children(){return[`To go to Reviews use shortcut `,r(s),` + `,r(c),`.`]}}),`
`]}}),`
`,t(n.p,{children:`The sidebar groups them:`}),`
`,t(n.ul,{get children(){return[`
`,t(n.li,{get children(){return t(n.strong,{children:`Pull requests`})}}),`
`,t(n.li,{get children(){return t(n.strong,{children:`Authored by me`})}}),`
`,t(n.li,{get children(){return t(n.strong,{children:`Assigned to me`})}}),`
`,t(n.li,{get children(){return t(n.strong,{children:`Involves me`})}}),`
`,t(n.li,{get children(){return t(n.strong,{children:`Review requests`})}}),`
`]}}),`
`,t(n.p,{get children(){return[t(n.strong,{children:`Open`}),`, `,t(n.strong,{children:`Closed`}),`, and `,t(n.strong,{children:`All`}),` switch which pull requests are shown. `,t(n.strong,{children:`List`}),` shows them in a list. `,t(n.strong,{children:`Board`}),` groups open pull requests into `,t(n.strong,{children:`Draft`}),`, `,t(n.strong,{children:`In review`}),`, `,t(n.strong,{children:`Checks failing`}),`, `,t(n.strong,{children:`Conflicts`}),`, `,t(n.strong,{children:`Ready to merge`}),`, and `,t(n.strong,{children:`Merged`}),`.`]}}),`
`,t(n.p,{get children(){return[t(n.strong,{children:`Filter`}),` narrows by status, priority, what a pull request is linked to, where it was started, repository, author, assignee, label, and review. `,t(n.strong,{children:`Sort`}),` orders by priority, recently updated, or newest.`]}})]}function u(e={}){let{wrapper:r}=e.components||{};return r?t(r,n(e,{get children(){return t(l,e)}})):l(e)}export{u as default};