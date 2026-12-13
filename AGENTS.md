# Hug

- After each update, run the relevant checks, then always commit, push, and publish a new GitHub release. Keep app versions and release tags in sync. Verify the released assets.
- Keep credentials, pairing keys, local diary data, and signing material out of this public repository.
- Use pnpm and run Wrangler with Node 22. Prefix heavy local builds and installs with `heavy`.
- The shared Tauri interface is in `app/`. The Mac runs in live development mode from a login LaunchAgent. Grindlewald's reference checkout is at `../Automation/Govee/Grindlewald`.
