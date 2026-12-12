# Wren landing site

The static landing page for Wren at <https://wren.ma2.dev>. Built with
[Astro](https://astro.build) and served as a Cloudflare Worker with static
assets (no Worker script). It is separate from the app: nothing here is
compiled into Wren.

This branch maintains the website separately from the app. Check the tagged
app release on GitHub before changing download links, features or install
instructions. Set the current release in `src/pages/index.astro`. The app
sources beside this directory can be older than the release.

## Updating the assets

- Capture only the offline demo with the released executable. Use
  `wren --screenshot out.png --page group,dark --size 1180x740` and repeat
  with light mode. Save the two group captures as `public/shots/chats-*.png`.
  Repeat for `channel`, `calendar` and `calls` under their own names. Check
  the gallery in each theme and refresh the 1200×630 social preview.
- The performance comparison uses two 120-second idle runs on the same M3
  MacBook Air. It compares Wren 0.3.11 with Teams 26334.2002.5446.5863.
  Each CSV under `public/benchmarks/` contains aggregate, per-second app
  measurements including helpers. The build computes average physical
  footprint and time-weighted CPU usage directly from those samples.
  Update the method, both clips and the data together when measuring again.
  Keep process IDs and personal data out of the samples.
- Run `npm run build` and check both download URLs against the tagged assets.
  Check the four views, theme preference, comparison toggle and setup links
  on a narrow phone and a desktop.

## Run locally

Needs Node.js 22 or newer.

```sh
cd site
npm ci
npm run dev        # http://localhost:4321, also bound to the network (--host)
npm run build      # writes dist/
npm run preview    # serves dist/
```

## Deploy

`wrangler.jsonc` names the Worker `site-wren`, serves `dist/` and attaches
the custom domain `wren.ma2.dev` (the `ma2.dev` zone must be on the same
Cloudflare account).

```sh
cd site
export CLOUDFLARE_API_TOKEN=...   # token with Workers Scripts and Workers Routes edit
export CLOUDFLARE_ACCOUNT_ID=...
npm run deploy                    # astro build && wrangler deploy
```

Wrangler creates the DNS record for the custom domain on the first deploy.
Fonts are self-hosted through Fontsource, so the page makes no third-party
requests.
