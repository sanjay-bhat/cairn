// The form is built by Vite, which imports `src/order.crn` through Cairn's plugin. The rules
// use no capability, so the plugin grants none. `/order` goes to `server.mjs` while
// developing.
import cairn from "cairn-lang/vite";

export default {
  plugins: [cairn()],
  server: { proxy: { "/order": "http://127.0.0.1:8787" } },
};
