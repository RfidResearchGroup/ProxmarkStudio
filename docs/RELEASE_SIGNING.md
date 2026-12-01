# Release signing

The public release workflow publishes unsigned Android APKs and an unsigned iOS
`.app` archive.  Signed copies are produced by the private repository
[ForestWeave/ProxmarkStudioReleaser](https://github.com/ForestWeave/ProxmarkStudioReleaser)
and published in a release **of that private repository**.  The public release
keeps only the unsigned build outputs.

## Flow

1. `Build` runs for a `v*` tag.  Its `release` job publishes the public release
   with all unsigned assets.
2. The `sign-request` job calls `.github/workflows/sign-request.yml`, which:
   * resolves the release id by tag through the API,
   * mints a short-lived GitHub App installation token for the private
     repository (Issues: write),
   * finds the single open issue labelled `release-signing`,
   * posts an HMAC-SHA256-signed comment with the tag, version, release id and
     channel.
3. The private workflow validates the comment, downloads
   `ProxmarkStudio-<version>-android-{universal,arm64}.apk` and
   `ProxmarkStudio-<version>-ios-arm64.app.zip` directly from the public
   release, checks each file against the release's `SHA256SUMS` asset, signs
   them, and creates or updates a release with the same tag in the private
   repository, containing:
   * `ProxmarkStudio-<version>-android-universal-signed.apk`,
   * `ProxmarkStudio-<version>-android-arm64-signed.apk`,
   * `ProxmarkStudio-<version>-ios-arm64.ipa` (App Store / TestFlight build,
     signed with an Apple Distribution certificate and an App Store profile).

   Android signing requires the production keystore secrets in the private
   repository; iOS signing requires the distribution certificate and profile.
   If one set is missing, that platform's job fails, while the other platform
   can still publish.  If the private repository has the `ASC_*` secrets, the
   `.ipa` is uploaded to App Store Connect/TestFlight after publishing;
   submitting it for App Store review remains a manual step.
4. The private workflow records the result (with a link to the private release)
   on the trigger issue.

Tagged builds also publish `ProxmarkStudio-<version>-android-universal.aab`
(Google Play upload bundle, all four ABIs).  Unlike the APKs it is built
unsigned, so the private pipeline can sign it with the Play **upload key**
without ending up with two certificates in the bundle; that step is documented
in the private repository's `docs/playstore-upload.md`.  Rolling `latest` builds
do not include an `.aab`.

Rolling `latest` builds are development builds and are **not** signed
automatically.

The iOS job runs on the `xcode-27` image (macOS 27 with Xcode 27 and the iOS
27 SDK) and refuses to build with an iOS SDK older than 27, because App Store
Connect requires the iOS 27 SDK from April 2027 (ITMS-90725). The app targets
iOS 15.0 (`bundle.iOS.minimumSystemVersion`), the oldest deployment target
Xcode 27 accepts and the floor App Store Connect enforces from the same date
(ITMS-90068). The job also inspects the built `.app` and fails if its
`Info.plist` reports a lower `MinimumOSVersion` or an SDK older than iOS 27.
Re-signing an older `.app` cannot fix either warning, so a release intended
for TestFlight must be rebuilt from a tag whose build used the iOS 27 SDK.

## Configuration

| Where | Name | Purpose |
| --- | --- | --- |
| this repo | `APP_ID` secret | GitHub App id |
| this repo | `APP_PRIVATE_KEY` secret | GitHub App private key |
| this repo | `RELEASE_TRIGGER_HMAC_KEY` secret | Signs the trigger comment; must equal the private repo's secret |
| this repo | `RELEASER_REPO` variable (optional) | Defaults to `ForestWeave/ProxmarkStudioReleaser` |
| this repo | `RELEASER_OWNER` / `RELEASER_REPO_NAME` variables (optional) | App installation owner and repository name; default `ForestWeave` / `ProxmarkStudioReleaser` |

The App only needs to be installed on `ForestWeave` (the private repository's
owner) with Issues: write.  Publishing the signed artifacts uses the private
workflow's own `GITHUB_TOKEN`; no App installation on `RfidResearchGroup` is
required.

The Android keystore and the iOS distribution material are stored only in the
private repository's secrets.  See its README for the exact names and for
`tools/secret_builder.py`, a small GUI that generates the secret values.

Certificate creation guides (based on the official documentation dated
2026-11-29) are in the private repository:

* [Android signing setup](https://github.com/ForestWeave/ProxmarkStudioReleaser/blob/main/docs/android-signing-setup.md)
* [iOS App Store signing setup](https://github.com/ForestWeave/ProxmarkStudioReleaser/blob/main/docs/ios-signing-setup.md)
* [App Store Connect upload setup](https://github.com/ForestWeave/ProxmarkStudioReleaser/blob/main/docs/appstore-connect-upload.md)

To request signing for a release that was published manually, run
**Actions → Request release signing → Run workflow** with the tag.

## Security

* The tag comes from the workflow ref and is validated against a semver grammar
  before it is used; the release id comes from the API, never from the tag.
* The comment body is built from validated values with `JSON.stringify`; the
  signer parses it as data and never evaluates it.  No trigger text reaches a
  shell.
* The private signer rejects forged, edited, stale, mis-targeted or
  non-canonical requests, and cross-checks the tag, version and asset
  checksums before signing anything.  It refuses to publish to the public
  repository even if misconfigured.
* `GITHUB_TOKEN` in the notifier is only used to read the release; the App token
  is scoped to one repository, one permission, and is discarded after the job.

The private repository documents the protocol in `docs/protocol.md`.
