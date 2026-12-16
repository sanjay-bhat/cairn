# Shared rules

An order's rules, written once in Cairn (`src/order.crn`): what is wrong with an order, and
what it costs. The form in the browser asks them as the buyer types, through the Vite
plugin; the server asks them again of whatever arrives, through the module `cairn build`
writes. One set of rules, so the two can't disagree.

```sh
# cairn-lang, from a release until v0.1 puts it on npm's registry (its README says more)
npm install --save-dev --ignore-scripts https://github.com/sanjay-bhat/cairn/releases/download/v0.0.X/cairn-lang-0.0.X.tgz
npm install --ignore-scripts
npm run rules    # cairn build src/order.crn: shared-rules.wasm, .mjs and .d.mts
npm test         # the rules' own tests
npm run server   # the order server, on 127.0.0.1:8787
npm run dev      # the form, with /order sent to the server
```

The rules use no capability: neither side grants them anything, and they can reach nothing
but what they are given. The price of an item comes from the rules' catalogue, never from
the form.
