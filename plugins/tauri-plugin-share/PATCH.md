# Local patch: iPad share sheet

Vendored from `tauri-plugin-share` 2.0.5 (MIT OR Apache-2.0).

Upstream 2.0.5 presents `UIActivityViewController` without a popover anchor.
On iPad, UIKit raises an exception during
`UIPopoverPresentationController presentationTransitionWillBegin` and the app
aborts with `SIGABRT` when the share action is used.

The patch in `ios/Sources/SharePlugin.swift`:

- locates a key/visible window across all `UIWindowScene`s (the first scene can
  be inactive on iPadOS 27);
- presents from the topmost view controller;
- sets `popoverPresentationController.sourceView` / `sourceRect` before
  presenting.

Only the iOS implementation changed; Android/desktop paths are untouched.
Upstream: https://github.com/lindongchen/tauri-plugin-share

## Xcode 27 / iOS 27 SDK

App Store builds now use Xcode 27, which rejects deployment targets below
iOS 15.0 and only exports Swift `@_cdecl` entry points that are `public`.
The package therefore declares `swift-tools-version:5.5` with `.iOS(.v15)`,
and `init_plugin_share` is `public`, matching the current Tauri plugin
template. The app itself targets the same iOS 15.0 floor.
