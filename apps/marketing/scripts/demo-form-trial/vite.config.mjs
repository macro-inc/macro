import { defineConfig } from "vite";
import solid from "vite-plugin-solid";
import svg from "vite-plugin-solid-svg";
import paths from "vite-tsconfig-paths";
import tailwind from "@tailwindcss/vite";
import { fileURLToPath } from "node:url";
import path from "node:path";
import fs from "node:fs";
const here = fileURLToPath(new URL(".", import.meta.url));
const web = path.resolve(here, "../../../web");
const src = web + "/src";
const css = fs
	.readFileSync(src + "/index.css", "utf8")
	.replace('@import "tailwindcss";', '@import "tailwindcss" source(none);')
	.replaceAll("./components/icon/", src + "/components/icon/")
	.replaceAll(
		"./features/onboarding/assets/",
		src + "/features/onboarding/assets/",
	)
	.replace(/^@source ['"].*$/gm, "");
const sources = [
	"/features/block-form/views",
	"/features/block-form/components/respond",
	"/features/scheduling/components",
	"/features/scheduling/views",
	"/components/ui",
];
fs.writeFileSync(
	here + "native-theme.css",
	css +
		"\n" +
		sources.map((s) => '@source "' + src + s + '";').join("\n") +
		'\n@source "./main.jsx";\nhtml, body, #root { min-height: 100%; margin: 0; color-scheme: dark; color: var(--color-ink); background-color: var(--color-surface-1, #121212); }',
);
export default defineConfig({
	root: here,
	base: "./",
	plugins: [
		solid(),
		svg({ defaultAsComponent: true }),
		paths({ projects: [web + "/tsconfig.json"] }),
		tailwind(),
	],
	resolve: {
		alias: [
			{ find: "@app/observability/flow", replacement: here + "preview-env.ts" },
			{
				find: "@app/observability/ui-operation",
				replacement: here + "preview-env.ts",
			},
			{
				find: "@solid-primitives/storage",
				replacement: here + "preview-env.ts",
			},
			{
				find: "@app/components/date-time-range/date-time-range-fields",
				replacement: here + "preview-env.ts",
			},
			{
				find: "@macro-inc/observability",
				replacement: here + "preview-env.ts",
			},
			{
				find: /^\.\.\/signals\/signals$/,
				replacement: here + "preview-env.ts",
			},
			{ find: /^@ui$/, replacement: here + "native-ui.ts" },
			{ find: "@websrc", replacement: web + "/src" },
		],
		dedupe: ["solid-js"],
	},
	build: {
		outDir: here + "build",
		assetsInlineLimit: 0,
		cssCodeSplit: false,
		modulePreload: false,
		rollupOptions: { output: { inlineDynamicImports: true } },
	},
});
