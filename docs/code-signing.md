# Code signing

Mega Mixer's installers are not signed yet, so Windows SmartScreen shows
"Windows protected your PC" the first time. Users can click **More info → Run anyway**.
This page explains how to get rid of that for free.

## Option 1: SignPath Foundation (free for open source)

[SignPath Foundation](https://signpath.org/) signs open-source projects with a
certificate issued to the foundation, at no cost.

1. Check the requirements on <https://signpath.org/terms>: OSI license (MIT is fine),
   public repository, builds made by CI from that repository, and the project's
   own releases only.
2. Apply at <https://signpath.org/apply> with the repository URL
   (`https://github.com/CafeConFenix/MegaMixer`).
3. Once accepted, SignPath gives you an **organization ID**, a **project slug**,
   a **signing policy slug** and an **API token**. Add them to GitHub:
   - *Settings → Secrets and variables → Actions → Secrets*: `SIGNPATH_API_TOKEN`
   - *… → Variables*: `SIGNPATH_ORGANIZATION_ID`, `SIGNPATH_PROJECT_SLUG`,
     `SIGNPATH_POLICY_SLUG`
4. The current `.github/workflows/build.yml` does **not** contain a SignPath
   signing step yet. Adding the secrets and variables alone will not sign anything.
   Once the project is accepted, the workflow must be updated to submit each
   Windows installer to SignPath and wait for the signed artifact before publishing
   the GitHub Release. Do not describe a release as signed until that workflow
   integration is implemented and its output has been verified.

SmartScreen also takes reputation into account: a freshly signed app may still
show the warning for the first few hundred downloads, then it disappears.

## Option 2: buy a certificate

An OV or EV code-signing certificate (roughly 200–400 €/year) works the same
way. Since 2023 the keys live in hardware tokens or cloud HSMs (Azure Trusted
Signing, DigiCert KeyLocker, SSL.com eSigner…), so pick one with a CI
integration and replace the SignPath step with the vendor's action.

## Later: automatic updates

Mega Mixer currently checks GitHub for a new release and offers a download
button. A fully automatic updater (download and install in the background)
needs `tauri-plugin-updater` and its own signing key, separate from code signing:

```bash
npx tauri signer generate -w ~/.tauri/mega-mixer.key
```

Store the private key and password as the `TAURI_SIGNING_PRIVATE_KEY` and
`TAURI_SIGNING_PRIVATE_KEY_PASSWORD` secrets, put the public key in
`tauri.conf.json` under `plugins.updater.pubkey`, and publish the generated
`latest.json` with each release.
