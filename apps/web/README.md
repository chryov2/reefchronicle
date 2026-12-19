# @reefchronicle/web

Public and collaborative web app: reef pages, shared dives, conservation dashboards,
organization and project administration. Svelte 5 + SvelteKit 2 with `adapter-node`
(provider-neutral Node server). **Never runs video AI.**

```sh
pnpm dev:web                                   # from the repo root (loads root .env)
pnpm --filter @reefchronicle/web check | lint | test | build
node apps/web/build                            # run the production build (PORT, HOST env)
```

Server-side code reads `API_BASE_URL` (`$env/dynamic/private`). SvelteKit options are passed
inline to `sveltekit()` in `vite.config.ts`.
