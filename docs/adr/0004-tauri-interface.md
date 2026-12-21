# Tauri interface

Status: Superseded by [ADR 0028](0028-rune-interface.md)

Opul previously used a Tauri 2 shell with React, Vite, Tailwind, and shadcn/ui. That adapter is retired. The Rust state machine remains the owner of workspaces, downloads, transfer capabilities, recovery, and persistence.

The historical interface contract lived here so the Rune migration could preserve exposed behavior. Product rules that still apply are recorded in the remaining ADRs and in the [Rune baseline](../rune/baseline.md). The supported application is the Rune shell in `src-rune`.
