# Publishing a version

Nothing here happens by itself: a tag prepares a draft, and only publishing that draft makes the version public and announces it to the apps that are installed.

## Once: the signing key

The app refuses any update that is not signed with this key. **If it is lost, people who installed the app can no longer be updated**: they have to download the next version by hand. If it is stolen, someone else can sign an update.

1. Create it, with a password. Run this yourself, on your computer, outside of the repository:

   ```bash
   npx tauri signer generate -w ~/.tauri/agentflow.key
   ```

2. Keep a copy of `~/.tauri/agentflow.key` and of its password in a password manager. Never commit it.
3. Put the content of `~/.tauri/agentflow.key.pub` in `src-tauri/tauri.conf.json`, at `plugins.updater.pubkey`, and commit it. It is public. While it is empty, the app says that it cannot be updated and a release is refused.
4. Give the private key to GitHub. The second command asks for the password:

   ```bash
   gh secret set TAURI_SIGNING_PRIVATE_KEY --repo Mrjojono/worknest < ~/.tauri/agentflow.key
   gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD --repo Mrjojono/worknest
   ```

5. Check that GitHub Actions are enabled on the repository (**Actions** tab), and that "immutable releases" is off in its settings: the lists of versions are replaced each time.

## Each version

1. Write the number everywhere, for instance `0.3.0-beta.2`. A `-` makes it a beta, offered only to those who have one:

   ```bash
   node scripts/release.mjs set 0.3.0-beta.2
   ```

2. Say what changes in `CHANGELOG.md`, under `## [0.3.0-beta.2] - 2027-01-31`. This text is shown in the app and on GitHub.
3. Check, then commit:

   ```bash
   node scripts/release.mjs check
   ```

4. Merge in `main`, and wait for the CI to pass on that commit: the release is refused otherwise.
5. Tag it and push the tag:

   ```bash
   git tag v0.3.0-beta.2
   git push origin v0.3.0-beta.2
   ```

6. The workflow **Release** builds the packages, checks their signatures, and creates a draft. Download the packages from the draft and try them, at least on Linux.
7. Publish the draft. This is what makes it public:

   ```bash
   gh release edit v0.3.0-beta.2 --repo Mrjojono/worknest --draft=false --prerelease=false --latest
   ```

   While there is no final version, a beta is marked as the latest one: GitHub only shows that one on the home page. The app does not look at this mark.

8. The workflow **Announce an update** then changes the lists that the app reads. They are in a release named `updates`, which it creates the first time, with a tag of the same name. Check the result:

   ```bash
   curl -L https://github.com/Mrjojono/worknest/releases/download/updates/beta.json
   ```

   The first time, look for updates from the version before, if there is one.

To give up before step 7, delete the draft and the tag. After it, do not replace the packages: publish a higher number. To stop offering a version, upload the `latest.json` of the previous one as `beta.json` (and `stable.json` for a final version) in the release `updates`. Those who installed it keep it.

## Before the first one

- [ ] The key exists, is saved elsewhere, and its public part is in `tauri.conf.json`
- [x] The two secrets are on GitHub
- [x] The CI passes on `main`
- [ ] The Linux packages of the draft were tried, and the update from one beta to the next
- [x] Someone tried the Windows and macOS packages, or the notes say that nobody did
- [x] The README no longer says that there is no published build

## What is not done

- The Windows installer and the macOS app are not signed with a paid certificate: both systems warn before the first start.
- There is no package for macOS on Intel, Linux on ARM, nor `.rpm`.
