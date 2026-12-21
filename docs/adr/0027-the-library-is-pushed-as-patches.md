# ADR 0027: The desktop pushes the library to the interface as patches

Status: Superseded by [ADR 0028](0028-rune-interface.md)

The Tauri interface subscribed to a per-webview channel and applied JSON patches to a React store. That transport is retired with the Tauri/React frontend.

The product rules that remain:

- The application actor's projection publisher (ADR 0024) is the source of library updates.
- A command settles when the matching receipt and a projection at least as new as that receipt's revision have arrived.
- Stale projections, by boot and sequence, change nothing.
- Presentation code does not own library state.

Rune reads those projections through direct Rust calls. It does not recreate the old JSON patch transport or React store.
