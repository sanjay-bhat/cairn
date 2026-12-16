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

`cairn run src/main.crn` serves it with Node on 127.0.0.1:8080 instead.

A capability the program comes to use (`Net`, `Clock`) is granted in two places on purpose:
`cairn.toml`'s `[run]` for `cairn run`, and `worker.mjs`'s `grant` for Cloudflare.
