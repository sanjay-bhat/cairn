# edge-starter

A Cairn program on a Cloudflare Worker. `src/handler.crn` answers each request,
`src/main.crn` hands it to `Http.Serve`, and `worker.mjs` is what Cloudflare runs: it makes
the program at the first request and grants it what it may do.

```sh
npm install --ignore-scripts
npm test          # the handler's tests, with no network
npm run dev       # builds, then runs the worker on your machine (wrangler dev)
npm run deploy    # builds, then deploys it (wrangler deploy)
npm run audit     # what you installed, against npm's advisories: run it in CI, daily
```

`npx --no-install cairn run src/main.crn` serves it with Node (24.20 or later) on 127.0.0.1:8080 instead.

A capability the program comes to use (`Net`, `Clock`) is granted in two places on purpose:
`cairn.toml`'s `[run]` for `cairn run`, and `worker.mjs`'s `grant` for Cloudflare.

## If npm says it has no such version

`package.json` asks npm for the exact `cairn-lang` that made this project. A person approves
each version before npm shows it, so npm can be a release or two behind, and `npm install`
then stops with `No matching version found for cairn-lang`. Take the newest one npm has:

```sh
npm install --save-dev --save-exact --ignore-scripts cairn-lang@latest
npx --no-install cairn --version
```

Then write the number that prints in `cairn.toml`, after `cairn =`: that line is the oldest
Cairn the project works with, and an older one stops there and says so.
