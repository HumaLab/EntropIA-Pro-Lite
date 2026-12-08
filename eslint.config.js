import eslint from '@eslint/js'
import globals from 'globals'
import tseslint from 'typescript-eslint'
import svelte from 'eslint-plugin-svelte'

const RESTRICTED_ELEMENTS_MESSAGE =
  'This app owns every glyph and control. Hand-written <svg> drifts from the icon contract (stroke 2, 24 grid) — use <ActionIcon name="..." />. A native <select> is drawn by the operating system outside the app theme — use Select or SelectTrigger. A native <progress> keeps the browser track — use ProgressBar. A native <textarea> repeats the field look by hand — use Textarea. Data visualisations and viewer overlays are exempt — see the SVG allowlist in eslint.config.js.'

export default tseslint.config(
  eslint.configs.recommended,
  ...tseslint.configs.recommended,
  ...svelte.configs.recommended,
  // Formatting is owned by prettier-plugin-svelte; disable conflicting stylistic rules.
  ...svelte.configs.prettier,
  {
    rules: {
      '@typescript-eslint/no-unused-vars': [
        'warn',
        // ignoreRestSiblings: the codebase strips fields via rest destructuring ({ a, ...rest }) => rest.
        { argsIgnorePattern: '^_', varsIgnorePattern: '^_', ignoreRestSiblings: true },
      ],
      '@typescript-eslint/no-explicit-any': 'warn',
    },
  },
  {
    // `.svelte.ts` modules use runes, so eslint-plugin-svelte hands them to its
    // own parser; they need the typescript-eslint parser behind it all the same.
    files: ['**/*.svelte', '**/*.svelte.ts'],
    languageOptions: {
      // Components run in the Tauri webview; no-undef needs the browser globals.
      globals: { ...globals.browser },
      parserOptions: {
        // Parse <script lang="ts"> blocks with the typescript-eslint parser.
        parser: tseslint.parser,
        extraFileExtensions: ['.svelte'],
      },
    },
    rules: {
      // Bare expressions inside $effect/$derived.by are the runes dependency-tracking idiom here.
      '@typescript-eslint/no-unused-expressions': 'off',
      // Reactive Maps follow a copy-on-write reassignment convention; flagged news are local caches.
      'svelte/prefer-svelte-reactivity': 'off',
      // Empty catch is the established best-effort pattern around localStorage access.
      'no-empty': ['error', { allowEmptyCatch: true }],
    },
  },
  // ─── Icon contract (see packages/ui/src/components/Button/ActionIcon.types.ts) ───
  // Every icon in the app goes through ActionIcon: one family, one geometry,
  // one closed size scale. These two rules are what keep that true.
  //
  // Both are `error`: the migration is done, so from here on a hand-written
  // icon is a build failure, not a note. Genuinely non-icon SVG (charts, viewer
  // overlays, third-party brand marks) belongs in the allowlist below.
  {
    files: ['apps/**/*.{ts,svelte}', 'packages/**/*.{ts,svelte}'],
    rules: {
      'no-restricted-imports': [
        'error',
        {
          paths: [
            {
              name: '@tabler/icons-svelte-runes',
              message:
                'Import icons through ActionIcon instead. Add the name to ACTION_ICON_NAMES and map it in ActionIcon.svelte.',
            },
          ],
          // The package also serves every glyph as its own module under
          // /icons/*. Restricting only the barrel would leave that door open.
          patterns: [
            {
              group: ['@tabler/icons-svelte-runes/*'],
              message:
                'Import icons through ActionIcon instead. Add the name to ACTION_ICON_NAMES and map it in ActionIcon.svelte.',
            },
          ],
        },
      ],
    },
  },
  // ─── Dates and numbers follow the app's language ───
  // `toLocaleString()` without a tag (or with `undefined`) uses the operating
  // system's language, so a Spanish app on an English system wrote 12/8 for
  // the 8th of December. Pass the app's tag, or use formatDate/formatDateTime.
  {
    files: ['apps/desktop/src/**/*.{ts,svelte}'],
    ignores: ['**/*.test.ts'],
    rules: {
      'no-restricted-syntax': [
        'error',
        {
          selector:
            "CallExpression[callee.property.name=/^toLocale(Date|Time)?String$/][arguments.length=0], CallExpression[callee.property.name=/^toLocale(Date|Time)?String$/] > Identifier.arguments:first-child[name='undefined'], CallExpression[callee.property.name=/^toLocale(Date|Time)?String$/] > ArrayExpression.arguments:first-child[elements.length=0]",
          message:
            'Without a locale this follows the OS, not the app. Use formatDate/formatDateTime from $lib/i18n, or pass intlLocale(...).',
        },
      ],
    },
  },
  {
    files: ['apps/**/*.svelte', 'packages/**/*.svelte'],
    rules: {
      'svelte/no-restricted-html-elements': [
        'error',
        {
          elements: ['svg', 'select', 'progress', 'textarea'],
          message: RESTRICTED_ELEMENTS_MESSAGE,
        },
      ],
    },
  },
  {
    // Textarea is the one place a native <textarea> is drawn.
    files: ['packages/ui/src/components/Textarea/Textarea.svelte'],
    rules: {
      'svelte/no-restricted-html-elements': [
        'error',
        {
          elements: ['svg', 'select', 'progress'],
          message: RESTRICTED_ELEMENTS_MESSAGE,
        },
      ],
    },
  },
  {
    // The allowlist. Every entry is SVG that is deliberately NOT an icon:
    //  - ActionIcon is the gate itself, and its in-house icons under ./icons are
    //    authored SVG by definition.
    //  - DocumentViewer draws annotation and layout geometry;
    //    CollectionAnalysisPanel draws a word cloud and a bar chart. Data, not icons.
    //  - AppShell carries the GitHub wordmark: a third-party brand mark, filled
    //    rather than stroked, on its own 16 grid. Redrawing it on our metric
    //    would misrepresent someone else's mark, so it stays verbatim.
    //  - Test hosts, mocks and fixtures stand in for real components and never ship.
    files: [
      'packages/ui/src/components/Button/ActionIcon.svelte',
      'packages/ui/src/components/Button/icons/*.svelte',
      // BorderBeam draws a light trail along a button's border: an effect, not an icon.
      'packages/ui/src/components/Button/BorderBeam.svelte',
      'packages/ui/src/components/DocumentViewer/DocumentViewer.svelte',
      'packages/ui/src/components/PdfMarkup/PdfMarkupLayer.svelte',
      'apps/desktop/src/views/CollectionAnalysisPanel.svelte',
      'apps/desktop/src/layout/AppShell.svelte',
      '**/__tests__/**',
      '**/__mocks__/**',
      '**/__fixtures__/**',
    ],
    rules: {
      'no-restricted-imports': 'off',
      'svelte/no-restricted-html-elements': 'off',
    },
  },
  {
    ignores: [
      '**/node_modules/**',
      '**/dist/**',
      '**/build/**',
      '**/target/**',
      '**/.turbo/**',
      '**/.svelte-kit/**',
      '**/coverage/**',
    ],
  }
)
