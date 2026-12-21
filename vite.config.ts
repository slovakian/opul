import ultraciteFmt from "ultracite/oxfmt";
import core from "ultracite/oxlint/core";
import { defineConfig } from "vite-plus";

const sharedIgnorePatterns = [
  // Agent skills and AI tooling
  "**/.agent/**",
  "**/.agents/**",
  "**/.aide/**",
  "**/.aider/**",
  "**/.claude/**",
  "**/.cline/**",
  "**/.codex/**",
  "**/.continue/**",
  "**/.copilot/**",
  "**/.cursor/**",
  "**/.gemini/**",
  "**/.opencode/**",
  "**/.pi/**",
  "**/.roo/**",
  "**/.windsurf/**",
  "skills-lock.json",
  "AGENTS.md",
  // Internal tooling and vendored plugins
  "**/.vite-hooks/**",
  "tools/oxlint/anti-slop/**",
  // Rust sources, builds, and manifests
  "src-rune/**",
  "src/**",
  "prototypes/**",
  "target/**",
  "**/*.toml",
  "Cargo.lock",
  // Generated datasets and static media assets
  "src-rune/resources/emoji/**",
  "assets/**",
  // Test results, coverage, reports, and build artifacts
  "test-results/**",
  "**/.build/**",
  "build/**",
];

export default defineConfig({
  clearScreen: false,
  fmt: {
    ...ultraciteFmt,
    ignorePatterns: [
      ...(ultraciteFmt.ignorePatterns ?? []),
      ...sharedIgnorePatterns,
    ],
  },
  lint: {
    env: core.env,
    extends: [core],
    ignorePatterns: [...(core.ignorePatterns ?? []), ...sharedIgnorePatterns],
    jsPlugins: [
      { name: "vite-plus", specifier: "vite-plus/oxlint-plugin" },
      { name: "anti-slop", specifier: "./tools/oxlint/anti-slop/index.ts" },
    ],
    rules: {
      "anti-slop/no-array-filter-map": "error",
      "anti-slop/no-chained-type-assertions": "error",
      "anti-slop/no-conditional-empty-object-spread": "error",
      "anti-slop/no-known-value-widening": "error",
      "anti-slop/no-module-mocking": "error",
      "anti-slop/no-object-parameters": "error",
      "anti-slop/no-reduce-accumulator-copy": "error",
      "anti-slop/no-reflect-apply": "error",
      "anti-slop/no-reflect-get": "error",
      "anti-slop/no-runtime-typeof": "error",
      "anti-slop/no-shape-in-symbol-names": "error",
      "anti-slop/no-unknown-parameters": "error",
      "anti-slop/no-unknown-returns": "error",
      "anti-slop/no-unknown-type-aliases": "error",
      "anti-slop/no-unsafe-dictionary-type": "error",
      "anti-slop/no-widen-then-assert": "error",
      "anti-slop/require-readable-spacing": "error",
      "anti-slop/require-safety-comment-for-type-assertion": "error",
      "oxc/no-accumulating-spread": "error",
      "vite-plus/prefer-vite-plus-imports": "error",
    },
  },
  staged: {
    // Rust sources are ignored by vp fmt; allow Rust-only commits to reach cargo fmt.
    "*": "vp fmt --no-error-on-unmatched-pattern",
  },
  test: {
    passWithNoTests: true,
  },
});
