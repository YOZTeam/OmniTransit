# One-time repository setup

1. Push to `main`.
2. Settings → Pages → Source: **GitHub Actions**.
3. Settings → Code security: enable private vulnerability reporting, Dependabot
   alerts and secret scanning. Leave CodeQL **default setup off** (the Security
   workflow runs CodeQL itself).
4. Actions → **Repository setup** → Run workflow. It creates labels and milestones.
5. After the first green CI run, protect `main`: require pull requests and the
   checks `CI passed` and `PR rules`.
6. Optional: add the secret `DISCORD_WEBHOOK_URL` to announce releases.

To release: update CHANGELOG.md and the version in Cargo.toml, then push a tag
such as `v0.1.0`. A tag with a dash (`v0.2.0-beta.1`) becomes a pre-release.

To test without releasing: Actions → Release → Run workflow, pick the branch and
system, and optionally run lint and tests first. The packages appear in a
**draft** pre-release under Releases, visible only to people who can push to the
repository. Delete the draft when you are done; publishing it would make it
public.

Releases are not code-signed yet, so Windows and macOS will warn users.
