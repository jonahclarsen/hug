# Food and Weights

This single-user app keeps a food diary, workouts, weigh-ins and progress photos. Start it locally with an empty database. The included upper/lower workout templates are examples. Edit a set to choose your own load and reps.

## Run on your computer

Install stable Rust using rustup, Node.js 22 and pnpm. Open a terminal in the extracted folder and run:

```sh
rustup target add wasm32-unknown-unknown
cargo install --locked worker-build@0.8.5
pnpm install
pnpm start
```

Open the local URL printed by Wrangler. The first build can take several minutes. Wrangler saves your entries in this folder under `.wrangler/state/`. Use the same folder on subsequent runs to keep your history.

## Customize quick adds

Open `src/nutrition.js` and find `const presets` near the top. Copy the milk entry and change its label, calories, protein, carbs and fat to match one serving of your food. Macro values are grams. Each entry creates a button. Clicking it logs one serving for the selected day.

## Optional Cloudflare setup

For photo or text AI food estimates, enable Workers AI on your own Cloudflare account, run `pnpm exec wrangler login`, then add this block to `wrangler.toml` and restart Wrangler. AI descriptions and attached food photos are sent to Cloudflare for estimation.

```toml
[ai]
binding = "AI"
remote = true
```

For private hosting, set a unique Worker name in `wrangler.toml`. Protect a hostname on your own domain with a Cloudflare Access self-hosted application and an Allow policy for your email before adding the hostname to the Worker. Add a `[[routes]]` block with your hostname as `pattern` and `custom_domain = true`. Leave `workers_dev = false`, set `preview_urls = false`, and deploy with `pnpm exec wrangler deploy` from this folder. Everyone allowed through Access shares one diary. Cloudflare creates fresh hosted storage on first use.

Run `cargo test` for the Rust tests. The bundled stylesheet is ready to use. Run `pnpm styles` after editing `assets/app.css`.

## Hug for Android and macOS

Hug uses the original diary's entry fields, preset, date navigation, and energy-weighted macro summary. Its shared interface runs in Tauri. Grindlewald's Android bridge, GitHub APK updater, and macOS development launch agent informed the native scaffolding. See [the Grindlewald license](LICENSE-grindlewald).

- **Mac.** Run `heavy pnpm install` once, then `./scripts/install-launch-agent.sh`. The script installs Hug.app in ~/Applications, registers a login LaunchAgent, and keeps the Tauri development watcher running. Click the dumpling in the menu bar. If you already have the Worker pairing key in a file, pass its path in `HUG_PAIRING_FILE` and the Worker origin in `HUG_SYNC_URL` on install to seed Mac sync.
- **Android.** Use JDK 17, Android SDK Platform 36, Build Tools 35.0.0 and NDK 27.2.12479018. Run `heavy pnpm android:prepare` followed by `heavy pnpm build:android` to make the ARM64 dev APK. Set the interval and time window in Settings. The end time is exclusive. Equal start and end means all day. Android can delay notifications due to idle mode and alarm permissions.
- **Claude.** Add a [Claude Console API key](https://platform.claude.com/settings/keys) in Settings and enable web search for the workspace. Hug uses Sonnet 5.5 and shows the returned model in chat. It checks source URLs against actual tool results, normalizes portions, averages comparable references, and requires approval before logging. Claude subscription usage is not available through this third-party sign-in. AI turns go directly to the Claude API and are kept in the current chat session. The diary sync service receives encrypted food records, including any notes and citations you save.
- **Sync.** On Android, copy the Worker URL and pairing key from the Mac’s Settings → Encrypted sync, then tap Sync now. For a separate installation, deploy `worker/wrangler.toml` with Wrangler on Node 22, generate a 32-byte pairing code with `generatePairingCode()` from `app/sync.mjs`, and provision only the derived `auth` as the Worker's `HUG_SYNC_AUTH` secret. Use the same code on both devices. Keep a recovery copy of the pairing code. The Worker cannot decrypt the diary.
- **APK updates.** Set `HUG_ANDROID_REPOSITORY` to the public GitHub release feed before packaging a signed build. The Android workflow signs tagged APKs and publishes `hug-arm64.apk`. Use a stable JKS with alias `hug` and configure the two `HUG_ANDROID_KEYSTORE_*` release secrets. Android confirms the publisher signature and may ask for installation approval. Debug APKs require manual updates.
- **Checks.** Run `pnpm test:hug` for nutrition calculations, source handling and encrypted merge behavior. Run `pnpm test:ui` to test the interface in installed Chrome with a fake Tauri backend. Set `HUG_UI_PATH` to use another Chromium.
