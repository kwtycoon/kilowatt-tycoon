// Publish the output of build.mjs to the Worker that already serves HOSTS.
// Needs CF_ACCOUNT_ID, and CF_API_TOKEN with edit access to Workers Scripts
// and Workers R2 Storage. Objects go up first, so the new version of the
// Worker never points at a file that is missing.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { readFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { pathToFileURL } from 'node:url'
import { BUCKET } from './build.mjs'

const HOSTS = ['v2.kwtycoon.com', 'v2.kilowatttycoon.com']
const WRANGLER = 'wrangler@4.176.0'
const KEEP = 10

/** The one Worker attached to every host. */
export function workerFor(domains, hosts) {
  const names = hosts.map(host => domains.find(d => d.hostname === host)?.service)
  const missing = hosts.filter((_, i) => !names[i])
  if (missing.length) throw new Error(`No Worker has the custom domain ${missing.join(' or ')}. Attach it, or set CF_WORKER_NAME`)
  if (new Set(names).size > 1) throw new Error(`The domains belong to different Workers: ${names.join(', ')}`)
  return names[0]
}

/** Commits to delete: all but the newest, and never the live one. */
export function stale(objects, live, keep = KEEP) {
  const newest = new Map()
  for (const { Key, LastModified } of objects) {
    const commit = /^builds\/([0-9a-f]{40})\//.exec(Key)?.[1]
    const time = Date.parse(LastModified)
    if (commit && !(newest.get(commit) >= time)) newest.set(commit, time)
  }
  newest.delete(live)
  return [...newest].sort((a, b) => b[1] - a[1]).slice(keep - 1).map(([commit]) => commit)
}

async function main(out) {
  const { CF_ACCOUNT_ID: account, CF_API_TOKEN: token, CF_WORKER_NAME: override } = process.env
  if (!account || !token) throw new Error('Set CF_ACCOUNT_ID and CF_API_TOKEN')
  const { commit, files } = JSON.parse(await readFile(join(out, 'site/artifacts/latest.json')))
  const { large } = await import(pathToFileURL(resolve(out, 'release.mjs')))

  const api = async path => {
    const response = await fetch(`https://api.cloudflare.com/client/v4${path}`, { headers: { Authorization: `Bearer ${token}` } })
    const body = await response.json().catch(() => ({}))
    if (!body.success) {
      const reason = body.errors?.map(e => e.message).join(', ') || 'no details'
      throw new Error(`Cloudflare returned ${response.status} for ${path.replace(account, 'ACCOUNT')}: ${reason}`)
    }
    return body.result
  }
  // An account token and a user token verify at different addresses.
  const { id } = await api(`/accounts/${account}/tokens/verify`).catch(() => api('/user/tokens/verify'))
  const worker = override || workerFor(await api(`/accounts/${account}/workers/domains`), HOSTS)
  console.log(`Deploying ${commit} to ${worker}`)

  // R2 accepts any API token over S3: its ID, and the hash of its value.
  const secret = createHash('sha256').update(token).digest('hex')
  if (process.env.GITHUB_ACTIONS) console.log(`::add-mask::${secret}`)
  const aws = (args, options) => execFileSync('aws', ['--endpoint-url', `https://${account}.r2.cloudflarestorage.com`, ...args], {
    encoding: 'utf8', maxBuffer: 64 * 1024 * 1024, stdio: ['ignore', 'pipe', 'inherit'], ...options,
    env: {
      ...process.env, AWS_ACCESS_KEY_ID: id, AWS_SECRET_ACCESS_KEY: secret, AWS_DEFAULT_REGION: 'auto',
      AWS_REQUEST_CHECKSUM_CALCULATION: 'when_required', AWS_RESPONSE_CHECKSUM_VALIDATION: 'when_required',
    },
  })
  const buckets = JSON.parse(aws(['s3api', 'list-buckets', '--output', 'json'])).Buckets ?? []
  if (!buckets.some(b => b.Name === BUCKET)) {
    console.log(`Creating R2 bucket ${BUCKET}`)
    aws(['s3api', 'create-bucket', '--bucket', BUCKET])
  }
  aws(['s3', 'cp', '--recursive', '--only-show-errors', join(out, 'bucket'), `s3://${BUCKET}/builds/${commit}/`])

  execFileSync('npx', ['--yes', WRANGLER, 'deploy', '--name', worker, '--message', commit], {
    cwd: out, stdio: 'inherit',
    env: { ...process.env, CLOUDFLARE_ACCOUNT_ID: account, CLOUDFLARE_API_TOKEN: token, WRANGLER_SEND_METRICS: 'false' },
  })

  for (const host of HOSTS) await check(`https://${host}`, commit, files, Object.keys(large))

  const listing = aws(['s3api', 'list-objects-v2', '--bucket', BUCKET, '--prefix', 'builds/', '--output', 'json'])
  for (const old of stale(JSON.parse(listing).Contents ?? [], commit)) {
    console.log(`Removing old build ${old}`)
    aws(['s3', 'rm', '--recursive', '--only-show-errors', `s3://${BUCKET}/builds/${old}/`])
  }
}

/** Wait for this commit, then open the page and every file kept in R2. */
export async function check(origin, commit, files, large, { tries = 30, pause = 4000 } = {}) {
  let seen
  for (let i = 0; i < tries && seen !== commit; i++) {
    if (i) await sleep(pause)
    seen = await fetch(`${origin}/artifacts/latest.json?${Date.now()}`)
      .then(r => r.json()).then(r => r.commit).catch(() => undefined)
  }
  if (seen !== commit) throw new Error(`${origin} serves ${seen ?? 'something else'}, not ${commit}`)
  const html = await (await fetch(`${origin}/`)).text()
  const engine = /kilowatt_tycoon-[0-9a-f]+_bg\.wasm/.exec(html)?.[0]
  if (!engine) throw new Error(`${origin} does not serve the game page`)
  const scores = await fetch(`${origin}/api/leaderboard`)
  if (!scores.ok || !Array.isArray(await scores.json())) throw new Error(`${origin} has no working leaderboard`)
  const paths = [engine, `${engine}.gz`, ...large, ...files.map(f => `artifacts/latest/${f.file}`)]
  for (const path of paths) {
    const response = await fetch(`${origin}/${path}`, { method: 'HEAD' })
    if (!response.ok) throw new Error(`${origin}/${path} returned ${response.status}`)
  }
  console.log(`${origin} serves ${commit} and all ${paths.length} large files and downloads`)
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await main(process.argv[2])
