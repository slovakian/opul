# App icon sources

`AppIcon.png` is the unchanged, full-bleed artwork from before PR #8. Keep it for branding. Its cream background is opaque, even though Finder displayed the old app with transparent corners.

`AppIcon-macOS.png` preserves that app's native appearance on a 1024px transparent canvas. It was exported with AppKit from Finder's rendering of the original icon on macOS 26.2. It includes the system's mask and margins, without cutting into or shrinking the original artwork by hand. This is the source for the shipped PNG. Keeping the native master checked in makes resizing reproducible without depending on the build machine's version of macOS or requiring full Xcode.

The Rune package copies `AppIcon-macOS.png` into `Contents/Resources/AppIcon.png`. `Scripts/build_icon.sh` can regenerate an ICNS from the native master when a packaged ICNS is needed.

Provenance of the native master: build the ICNS with the pre-PR `Scripts/build_icon.sh` from commit `aaab364`, place it in a temporary app with `CFBundleIconFile` pointing to it, then render `NSWorkspace.shared.icon(forFile: appPath)` into a 1024px RGBA `NSBitmapImageRep`. The original artwork's SHA-256 is `45656fa471420237fbae262b97801b90478720656b97919bfe3cdcd0204fffbf`.

# Download folder artwork

`download-folder.png` is the unchanged 1254px generated master for the folder shown beside each download in list rows and the details sheet. Keep it for future re-exports. Its SHA-256 is `e45ee683cefa46ea44e926e062027bb4819228e3e3334f148bb9dff7d9fda7f4`.

`download-folder-144.png` is the 144px export (48px at 3x) retained from the previous interface. To regenerate it: drop the nearly transparent specks left over from background removal (keep the largest connected region with alpha ≥ 32, plus a 3px margin), crop to that region, center it on a square transparent canvas, and downscale with Lanczos using premultiplied alpha. Keep it full-color RGBA: palette quantization causes banding once the color filters boost saturation.

`opul-icon.png` and `opul-logo.png` are the retained product marks. The disposable visual prototype loads `opul-icon.png`.
