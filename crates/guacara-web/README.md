# guacara-web

Guácara in WebAssembly, for the browser extension's own vaults: the library and the providers that need nothing but the
network or a file, with the page's `fetch` and storage as the host's and the person asked in the page. One instance holds one vault, and is asked
in JSON, one question at a time.

It is built with the extension (`node tools/build.mjs` in `clients/browser`), and is no library for others.
