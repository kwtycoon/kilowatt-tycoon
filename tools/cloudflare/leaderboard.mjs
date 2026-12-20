// The v2 leaderboard: one SQLite Durable Object behind /api/leaderboard.
//   GET  ?limit=10                          [{ player_name, score }]
//   POST { player_id?, player_name, score } { id, player_name, score }
// A player's ID is what lets them raise their score, so only the player who
// submitted ever receives it. Scores come from the browser and are not proof.
const json = (body, status = 200) => Response.json(body, { status, headers: { 'Cache-Control': 'no-store' } })

function cleanName(value) {
  const name = typeof value === 'string' ? value.replace(/[\p{C}\s]+/gu, ' ').trim() : ''
  return [...name].slice(0, 32).join('') || 'Player'
}

export class Leaderboard {
  constructor(state) {
    this.sql = state.storage.sql
    this.sql.exec(`CREATE TABLE IF NOT EXISTS scores (
      id TEXT PRIMARY KEY, player_name TEXT NOT NULL, score INTEGER NOT NULL, updated_at INTEGER NOT NULL)`)
    this.sql.exec('CREATE INDEX IF NOT EXISTS by_score ON scores (score DESC, updated_at)')
  }

  async fetch(request) {
    if (request.method === 'GET') {
      const asked = Number(new URL(request.url).searchParams.get('limit') ?? 10)
      const limit = Number.isInteger(asked) ? Math.min(Math.max(asked, 1), 100) : 10
      return json(this.sql.exec(
        'SELECT player_name, score FROM scores ORDER BY score DESC, updated_at LIMIT ?', limit).toArray())
    }
    const body = await request.json().catch(() => null)
    if (!Number.isSafeInteger(body?.score)) return json({ error: 'Expected a whole number score' }, 400)
    if (typeof body.player_id === 'string') {
      this.sql.exec('UPDATE scores SET score = ?, updated_at = ? WHERE id = ? AND score < ?',
        body.score, Date.now(), body.player_id, body.score)
      const [row] = this.sql.exec('SELECT id, player_name, score FROM scores WHERE id = ?', body.player_id).toArray()
      if (row) return json(row)
    }
    const row = { id: crypto.randomUUID(), player_name: cleanName(body.player_name), score: body.score }
    this.sql.exec('INSERT INTO scores VALUES (?, ?, ?, ?)', row.id, row.player_name, row.score, Date.now())
    return json(row, 201)
  }
}

export async function leaderboard(request, env) {
  if (request.method === 'POST') {
    // JSON keeps other sites' pages out: browsers ask first, and we refuse.
    if (!request.headers.get('content-type')?.startsWith('application/json')) return json({ error: 'Expected JSON' }, 415)
    if (!(Number(request.headers.get('content-length')) <= 1024)) return json({ error: 'Too large' }, 413)
    const { success } = await env.SUBMISSIONS.limit({ key: request.headers.get('cf-connecting-ip') ?? 'local' })
    if (!success) return json({ error: 'Too many scores, try again in a minute' }, 429)
  } else if (request.method !== 'GET') {
    return new Response(null, { status: 405, headers: { Allow: 'GET, POST' } })
  }
  return env.LEADERBOARD.get(env.LEADERBOARD.idFromName('v2')).fetch(request)
}
