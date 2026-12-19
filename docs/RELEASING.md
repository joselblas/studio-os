# Releasing Studio OS

## What is built
macOS on Apple silicon (aarch64) only. The workflow builds the `.app`, `.dmg`, the updater bundle (`.app.tar.gz`) and its `.sig`, and uploads `latest.json` to the GitHub Release. Other platforms are not built.

## Signing setup (one time)
The updater refuses any update whose signature does not match the public key in `src-tauri/tauri.conf.json` (`plugins.updater.pubkey`).

1. Generate a key pair (done once, keep the private key out of the repo):
   `npx tauri signer generate -w ~/.tauri/studio-os.key`
2. Put the public key (`~/.tauri/studio-os.key.pub`) in `tauri.conf.json` under `plugins.updater.pubkey`.
3. Add two repository secrets (Settings > Secrets and variables > Actions):
   - `TAURI_SIGNING_PRIVATE_KEY`: the full contents of the private key file.
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: its password.
   With the GitHub CLI: `gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.tauri/studio-os.key`.

If the private key or its password is lost, installed apps can no longer receive updates and the public key in the app must be replaced with a new release installed by hand.

## Update endpoint
`https://github.com/joselblas/studio-os/releases/latest/download/latest.json`. Clients fetch it without credentials, so the repository must be public (or the endpoint must be hosted elsewhere).

## Cut a release
1. Bump the version in `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`, add a `## <version>` section to `CHANGELOG.md`, and run `node scripts/check-version.mjs`.
2. Commit, then `git tag vX.Y.Z && git push origin main --tags`.
3. The workflow checks versions, runs the Rust tests, builds, signs and publishes the release.
4. Verify: the release has the `.dmg`, `.app.tar.gz`, `.app.tar.gz.sig` and `latest.json`, and every URL in `latest.json` resolves.

## Local signed build
`TAURI_SIGNING_PRIVATE_KEY=~/.tauri/studio-os.key TAURI_SIGNING_PRIVATE_KEY_PASSWORD=... npm run tauri build`
