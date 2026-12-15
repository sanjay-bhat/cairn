// The worker Cloudflare runs (decision 0046). A worker may not compile WebAssembly from
// bytes, so this imports the module wrangler compiled, and makes the program's instance at
// the first request, never before one. What the program may do is granted here: a
// capability its code uses and this list doesn't have stops it when it loads.
import compiled from "./edge-starter.wasm";
import { instantiate } from "./edge-starter.mjs";

let made;

export default {
  async fetch(request) {
    made ??= instantiate({ module: compiled, grant: ["Serve"], serve: { listen: false } });
    return (await made).serve.handle(request);
  },
};
