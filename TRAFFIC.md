# Clash Verge Traffic Edition

Personal GPL-3.0 fork of Clash Verge Rev for Windows x64. It retains the upstream app identity, installation directory, profiles, and traffic database to support existing users.

## In-app updates

Install a Traffic Edition bootstrap build once. The app then checks `https://github.com/Samtsirhc/clash-verge-traffic/releases/latest/download/latest.json` and verifies installer signatures with this fork's public key. Updates are downloaded and installed through the existing updater; a brief app/core restart and Windows administrator prompt may still be required. Official release packages are not part of this channel.

Versions use `UPSTREAM-traffic.REVISION`, for example `2.5.5-traffic.1` then `2.5.5-traffic.2`. Build metadata (`+traffic`) cannot order successive releases and is not used. A higher upstream version starts at revision 1.

## Releasing

1. Merge and review changes on `traffic`, including the automatic upstream sync review branch when applicable.
2. Update `traffic-release.json`, package.json, src-tauri/Cargo.toml, and src-tauri/tauri.conf.json consistently. Keep this fork's updater endpoint and signing key. Run `node scripts/traffic-release.mjs check` and the checks in Traffic CI.
3. Push an immutable `traffic-vVERSION` tag from `traffic`. Traffic Release builds Windows x64, signs the installer with repository secrets, validates the draft release assets, then publishes the release and its updater manifest together.
4. Never upload an unsigned installer or substitute an official installer into this channel. Never retag an already published version; increment the traffic revision instead.

The publishing step converts the draft's GitHub API asset URLs into public download URLs, verifies asset ownership and signatures in the manifest, then publishes. If only this final metadata step fails after a signed build succeeds, dispatch Traffic Release on `traffic` with `finalizeDraft` enabled to validate and publish the existing draft without recompiling. This must only be used for a previously signed build of the current version.

The required repository secrets are `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Back up both outside Git. Only the public key belongs in source. Losing the signing key requires another bootstrap installation. Keep the previous release available for rollback.

## Following upstream

Traffic Upstream Sync checks stable upstream releases daily and can also be dispatched manually. A clean merge produces a review branch, CI run, and tracking issue with a pull-request comparison link; conflicts create a maintenance issue and do not publish an update. Changes are not installed merely because upstream released a tag. CI must pass and a versioned release must be published first. Workflows cannot approve pull requests.

Only Traffic CI, Traffic Release, and Traffic Upstream Sync are enabled in this fork. Inherited upstream workflows remain in source for future merges, but must stay disabled in repository Actions settings.

## Traffic data

The recorder stores SQLite history in the existing user data directory. Reports use minute/day rollups with independent read connections. Sampling remains approximately one second; visible moving reports refresh every ten seconds and fixed past intervals do not poll. Historical records, account subscriptions, private logs, local databases, and extracted application icons must never be committed or attached to releases.

First startup creates rollups if needed. Raw byte counts are preserved. Returning to an older recorder and then upgrading rebuilds stale rollups. Local observation remains distinct from a provider bill and cannot recover missed short connections or periods when the app was stopped.
