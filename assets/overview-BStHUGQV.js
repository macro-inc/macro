import{V as e,et as t}from"./cream-preview-DQYBd2LR.js";function n(t){let n={a:`a`,code:`code`,h2:`h2`,li:`li`,ol:`ol`,p:`p`,pre:`pre`,strong:`strong`,...t.components};return[e(n.p,{children:`Macro's MCP endpoint is:`}),`
`,e(n.pre,{get children(){return e(n.code,{className:`language-text`,children:`https://mcp-server.macro.com/mcp
`})}}),`
`,e(n.p,{children:`The server is remote; no local process is required. Authentication happens through Macro's OAuth flow when the client connects. Sign in with Google, a code sent to your email, or a password.
MCP access is available on every Macro plan, including Free.`}),`
`,e(n.h2,{id:`claude`,children:`Claude`}),`
`,e(n.p,{get children(){return[`Add a `,e(n.a,{href:`https://support.claude.com/en/articles/11175166-get-started-with-custom-connectors-using-remote-mcp`,children:`custom connector in Claude`}),`. Name it `,e(n.strong,{children:`Macro`}),`, enter the MCP endpoint above, and sign in to Macro when prompted.`]}}),`
`,e(n.h2,{id:`chatgpt`,children:`ChatGPT`}),`
`,e(n.p,{get children(){return[`If your ChatGPT workspace supports `,e(n.a,{href:`https://help.openai.com/en/articles/12584461-connecting-custom-mcp-servers-in-chatgpt`,children:`custom MCP apps`}),`, create a custom app named `,e(n.strong,{children:`Macro`}),`, enter the MCP endpoint above, and use OAuth to sign in to Macro. Your ChatGPT workspace settings determine who can add and use custom apps.`]}}),`
`,e(n.h2,{id:`claude-code`,children:`Claude Code`}),`
`,e(n.pre,{get children(){return e(n.code,{className:`language-bash`,children:`claude mcp add --transport http macro https://mcp-server.macro.com/mcp
`})}}),`
`,e(n.p,{get children(){return[`Start Claude Code, use the `,e(n.code,{children:`macro`}),` MCP server, and complete the browser sign-in flow when prompted.`]}}),`
`,e(n.h2,{id:`codex-cli`,children:`Codex CLI`}),`
`,e(n.pre,{get children(){return e(n.code,{className:`language-bash`,children:`codex mcp add macro --url https://mcp-server.macro.com/mcp
`})}}),`
`,e(n.p,{get children(){return[`Start Codex CLI, invoke the `,e(n.code,{children:`macro`}),` MCP server, and complete the OAuth login flow in the browser.`]}}),`
`,e(n.h2,{id:`connect-from-a-remote-machine`,children:`Connect from a remote machine`}),`
`,e(n.p,{children:`If your client runs on another machine, such as over SSH or in a container, a browser on your computer can't reach the client when sign-in finishes. Sign in like this instead:`}),`
`,e(n.ol,{get children(){return[`
`,e(n.li,{get children(){return[`Start the login on the remote machine. For Claude Code, run `,e(n.code,{children:`claude mcp login macro --no-browser`}),`. For Codex CLI, run `,e(n.code,{children:`codex mcp login macro`}),`.`]}}),`
`,e(n.li,{children:`Open the printed link in a browser on your computer.`}),`
`,e(n.li,{get children(){return[`Select `,e(n.strong,{children:`The app I'm connecting runs on another machine`}),`, then choose how to sign in.`]}}),`
`,e(n.li,{get children(){return[`After you sign in, Macro shows a link and a `,e(n.code,{children:`curl`}),` command. If your client asks for a redirect URL, as Claude Code does, paste the link. Otherwise, run the `,e(n.code,{children:`curl`}),` command on the remote machine while the client is waiting, as with Codex CLI.`]}}),`
`]}}),`
`,e(n.h2,{id:`ide--json-configuration`,children:`IDE / JSON Configuration`}),`
`,e(n.p,{get children(){return[`For editors that accept JSON MCP server config, add this under `,e(n.code,{children:`mcpServers`}),`:`]}}),`
`,e(n.pre,{get children(){return e(n.code,{className:`language-json`,children:`{
  "macro": {
    "type": "http",
    "url": "https://mcp-server.macro.com/mcp"
  }
}
`})}}),`
`,e(n.p,{children:`Trigger a connection from the editor and finish the browser login flow.`})]}function r(r={}){let{wrapper:i}=r.components||{};return i?e(i,t(r,{get children(){return e(n,r)}})):n(r)}export{r as default};