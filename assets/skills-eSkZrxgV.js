import{V as e,et as t}from"./cream-preview-DX971XbI.js";function n(t){let n={a:`a`,code:`code`,h2:`h2`,li:`li`,p:`p`,strong:`strong`,ul:`ul`,...t.components};return[e(n.p,{get children(){return[`A skill is a saved set of instructions an `,e(n.a,{href:`/agents#guide`,children:`agent`}),` follows, for example a release notes format or a contract review checklist.`]}}),`
`,e(n.h2,{id:`guide-creating-a-skill`,children:`Creating a skill`}),`
`,e(n.p,{get children(){return[`Choose `,e(n.strong,{children:`Skill`}),` from the `,e(n.strong,{children:`Create`}),` menu. Enter a name and instructions, then click `,e(n.strong,{children:`Create Skill`}),`. `,e(n.strong,{children:`New skill`}),` is also available from the `,e(n.code,{children:`/`}),` menu in an agent composer.`]}}),`
`,e(n.p,{get children(){return[`Skills are documents. They are stored in `,e(n.a,{href:`/drive#guide`,children:`Drive`}),` and shared like other documents. Agents use the current version of a skill.`]}}),`
`,e(n.h2,{id:`guide-using-a-skill`,children:`Using a skill`}),`
`,e(n.p,{get children(){return[`Type `,e(n.code,{children:`/`}),` in an agent composer to open the skills menu and attach a skill to the message. Skills can also be @mentioned.`]}}),`
`,e(n.p,{children:`Agents search your skills by name and use a matching skill without it being attached. The description is what tells an agent a request needs the skill, so say when to use it, and when not to.`}),`
`,e(n.h2,{id:`guide-built-in-skills`,children:`Built-in skills`}),`
`,e(n.ul,{get children(){return[`
`,e(n.li,{get children(){return[e(n.strong,{children:`Catch Me Up`}),`: summary of activity since you were last active`]}}),`
`,e(n.li,{get children(){return[e(n.strong,{children:`What I Did Yesterday`}),`: summary of your activity from the previous day`]}}),`
`,e(n.li,{get children(){return[e(n.strong,{children:`Configure Agent`}),`: changes an agent's instructions or settings`]}}),`
`]}}),`
`,e(n.p,{children:`Built-in skills cannot be edited or deleted.`}),`
`,e(n.h2,{id:`guide-mcp`,children:`MCP`}),`
`,e(n.p,{get children(){return[`Agents and `,e(n.a,{href:`/docs/AI/mcp/overview`,children:`MCP clients`}),` access skills with `,e(n.code,{children:`ListSkills`}),`, `,e(n.code,{children:`SearchSkills`}),`, and `,e(n.code,{children:`ReadSkill`}),`.`]}})]}function r(r={}){let{wrapper:i}=r.components||{};return i?e(i,t(r,{get children(){return e(n,r)}})):n(r)}export{r as default};