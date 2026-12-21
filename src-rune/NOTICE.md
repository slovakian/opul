# Owned Rune controls

`src/components.rs` adapts the button, text input and progress construction in Rune-kit's `actions.rs`, `text_input.rs` and `feedback.rs` at upstream revision `cca5df6fafb4721d96fe105f126ebfd2ec351bb6`. `src/effects.rs` owns the production progress, empty-track sheen, text shimmer, status crossfade and witnessed-completion primitives used by the library rows.

The owned menu surface also adapts `menu.rs` at that revision: modal focus, roving items, fitted anchoring, dismissal and trigger restoration. Owned popover and dialog surfaces adapt Rune-kit's overlay and dialog construction at the same revision, including nested dismissal and trigger restoration. The owned sheet adapts Rune-kit's dialog/sheet composition at the same revision, using shadcn/Base UI as the behavior reference for named titles, close controls, focus containment, nested dismissal and outside-click consumption. The sidebar disclosure uses Rune's hover-group/focus styling and keyboard handlers. Shared list and table surfaces follow the composition of Rune-kit's `list.rs` and `table.rs` at the same revision, without virtualisation or a Rune-kit runtime dependency. Product navigation and preference ordering are implemented here; no Rune-kit runtime dependency is introduced.

Copyright 2026 Anomaly, MIT. The full notice is in [LICENSE-Rune](LICENSE-Rune). The reduced controls use Opul's semantic tokens and core capabilities. The folder outline is drawn here. The production package does not depend on `rune-kit`.

The shared Rune dependency and all five workspace patches use the same audited revision as #100. The disposable prototypes retain their independent lockfiles.
