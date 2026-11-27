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
