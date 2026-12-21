# The v2 site

After the checks on a push to `main` pass, the `deploy-cloudflare` job in [CI](../../.github/workflows/ci.yml) publishes the tested archive to [kwtycoon.com](https://kwtycoon.com). The GitHub environment is named `v2` and only accepts deployments from `main`. The public game supports solo play. The connected host stays private.

Bind both `kwtycoon.com` and `www.kwtycoon.com` to the same Worker. Requests run through the Worker before static assets so HTTP and www return a single 308 to the HTTPS root domain, preserving paths and queries. Existing saves on other origins stay there. A redirect cannot transfer them.

One Cloudflare Worker, described in [`wrangler.jsonc`](wrangler.jsonc), serves the game and leaderboard.

| Part | Served from |
| --- | --- |
| The game | Static assets, up to 25 MiB a file. The [Worker](worker.mjs) answers for a larger file from its `.gz` copy. |
| `/api/leaderboard` | A [SQLite Durable Object](leaderboard.mjs) named `v2`, used for production. |

[`stage.sh`](stage.sh) lays out the tested game archive and names the leaderboard in the page's `data-leaderboard` attribute. Any other copy of the build has none and never posts scores. A native build can set `KWT_LEADERBOARD_URL`. The job then runs the Worker with those files under `wrangler dev`, deploys with Wrangler, and checks the canonical files and redirects with [`check.sh`](check.sh). A newer push cancels the run before it, so only the last of a quick series goes live. `node --test tools/cloudflare/test.mjs` checks the staging and the Worker.

After the expected version appears, the HTTPS root domain must serve the exact launcher and both forms of the engine. The verifier retries individual failed checks up to five times. Each retry reads a fresh response. Accepting an invalid score fails immediately. If a check stays red, the Actions annotation names the address, check and expected commit. To repeat it against the staged build, run `bash tools/cloudflare/check.sh target/cloudflare https://kwtycoon.com`.

- **Undo a release:** in Cloudflare, open the `kwtycoon` Worker, then Deployments and Rollback. This doesn't work across a change of save format, because an older game refuses newer saves.
- **Remove a score:** open the Durable Object named `v2` in Data Studio and delete the row.
- **Add an address:** add a custom domain to the Worker in Cloudflare, and list it in the job's last step.
- **Access:** CI needs the secrets `CF_ACCOUNT_ID` and `CF_API_TOKEN`. The token needs only the Workers Editor role on the `kwtycoon` Worker.

`?quality=full` shows the usual mallard, because the full one is over 25 MiB even when compressed.
