# The v2 site

When every check has passed on a push to `v2`, the `deploy-v2` job in [CI](../../.github/workflows/ci.yml) publishes that build to [v2.kwtycoon.com](https://v2.kwtycoon.com) and [v2.kilowatttycoon.com](https://v2.kilowatttycoon.com). The site is solo play only, with no host behind it.

One Cloudflare Worker, described in [`wrangler.jsonc`](wrangler.jsonc), serves both:

| Part | Served from |
| --- | --- |
| The game | Static assets, up to 25 MiB a file. The [Worker](worker.mjs) answers for a larger file from its `.gz` copy. |
| `/api/leaderboard` | A [SQLite Durable Object](leaderboard.mjs) named `v2`, shared by both addresses. |

[`stage.sh`](stage.sh) lays out the tested game archive and names the leaderboard in the page's `data-leaderboard` attribute. Any other copy of the build has none and never posts scores. A native build can set `KWT_LEADERBOARD_URL`. The job then runs the Worker with those files under `wrangler dev`, deploys with Wrangler, and compares what both addresses serve with [`check.sh`](check.sh). A newer push cancels the run before it, so only the last of a quick series goes live. `node --test tools/cloudflare/test.mjs` checks the staging and the Worker.

After the expected version appears, each address must serve the exact launcher and both forms of the engine. The verifier retries individual failed checks up to five times. Each retry reads a fresh response. Accepting an invalid score fails immediately. If a check stays red, the Actions annotation names the address, check and expected commit. To repeat it against the staged build, run `bash tools/cloudflare/check.sh target/cloudflare https://v2.kwtycoon.com https://v2.kilowatttycoon.com`.

- **Undo a release:** in Cloudflare, open the `kwtycoon` Worker, then Deployments and Rollback. This doesn't work across a change of save format, because an older game refuses newer saves.
- **Remove a score:** open the Durable Object named `v2` in Data Studio and delete the row.
- **Add an address:** add a custom domain to the Worker in Cloudflare, and list it in the job's last step.
- **Access:** CI needs the secrets `CF_ACCOUNT_ID` and `CF_API_TOKEN`. The token needs only the Workers Editor role on the `kwtycoon` Worker.

Saves belong to the address they were made on, so a company started on one address isn't on the others. `?quality=full` shows the usual mallard, because the full one is over 25 MiB even when compressed.
