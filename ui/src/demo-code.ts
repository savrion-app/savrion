/// Answers with code in them, for `?codes`: a file with its name, a change as + and − lines, a long file that folds, a command,
/// a name in the first line, and code without a name. With `?many` too, the long chat has one of them in every answer.

const plans = Array.from({ length: 64 }, (_, i) => i % 8 === 0 ? `  // Plans for group ${i / 8 + 1}` : `  { id: 'plan-${i}', name: 'Plan ${i}', weeks: ${(i % 12) + 1}, price: ${(i * 7) % 90 + 10}_00 },`).join('\n')

export const CODES = [
  '### One bundler now does what used to take two\n\nIt still works on the old iPads you told me about. The settings block that is left:\n\n```ts title="vite.config.ts"\nimport { defineConfig } from \'vite\'\nimport react from \'@vitejs/plugin-react\'\n\nexport default defineConfig({\n  plugins: [react()],\n  build: {\n    target: \'safari15\',\n    sourcemap: true,\n  },\n})\n```\n\nThe rest are defaults that already matched yours.',
  '### What changed in the config\n\n```diff\n--- a/vite.config.ts\n+++ b/vite.config.ts\n@@ -12,5 +12,6 @@ export default defineConfig({\n   build: {\n+    target: \'safari15\',\n     sourcemap: true,\n-    rollupOptions: { output: { manualChunks: split } },\n+    rolldownOptions: { output: { codeSplitting: true } },\n   },\n@@ -31,3 +32,3 @@\n   server: {\n-    port: 3000,\n+    port: 8080,\n   },\n```\n\nThe new default leaves out browsers from before 2023. You told me some parents have iPads that stay on iPadOS 15, so I added `target: \'safari15\'`.',
  `### Every plan in one list\n\nThe old list was spread over three files. Now it's one:\n\n\`\`\`ts:src/billing/plans.ts\nexport const plans = [\n${plans}\n]\n\`\`\`\n\nNothing reads the old files anymore.`,
  '### Build it again\n\n```sh\npnpm build\n```\n\nIt takes 9 seconds on this computer. It was 41.',
  '### The seed script\n\n```py\n# scripts/seed.py\nfrom app import db\n\ndef seed():\n    for n in range(40):\n        db.add_lesson(coach="Sam", week=n % 12)\n    db.commit()\n```\n\nRun it once after a fresh database.',
  '### What the log said\n\n```\nGET /api/orders 200 12ms\nPOST /api/pay 409 31ms\nPOST /api/pay 200 18ms\n```\n\nThe 409 is the bank saying it already has this order.',
]
