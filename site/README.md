# site

The Next.js landing page. The only component of this repository that deploys to a server.

## Design

Three variants, all in the pinned blood-lang.org taste (ADR-0011):

- `/` — reference-inherited: near-black paper, ink grain, red stamps, the reference's own honesty devices
- `/editorial` — same palette, serif, chapters and a ledger
- `/terminal` — mono, with a live fixture-file palette demo as the signature

The winner becomes `/` and the others retire.

## Rules that bind this site

1. Zero third-party requests at runtime. No external fonts, no analytics, no beacons.
2. Every number is labeled "target" or "measured", with methodology. Never invented.
3. No fake download buttons, no waitlist theater. The download section stays empty until a build exists.

## Run

```sh
pnpm install
pnpm --filter navigate-site dev
```

## Deploy (Vercel, free tier)

1. Import the repository in Vercel.
2. Set the root directory to `site`.
3. Framework preset: Next.js. No environment variables, no integrations.
4. Every merge to `main` deploys. Nothing else in this repo ever deploys anywhere.
