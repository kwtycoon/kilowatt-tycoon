// The v2 leaderboard: one SQLite Durable Object behind /api/leaderboard.
//   GET  ?limit=10                          [{ player_name, score }]
//   POST { player_id?, player_name, score } { id, player_name, score }
// A player's ID is what lets them raise their score, so only the player who
// submitted ever receives it. Scores come from the browser and are not proof.
// To remove an entry, open the object named v2 in Cloudflare's Data Studio.

// Far above any honest company.
const MOST = 1e9

const json = (body, status = 200) => Response.json(body, { status, headers: { 'Cache-Control': 'no-store' } })

function cleanName(value) {
  const name = typeof value === 'string' ? value.replace(/[\p{C}\s]+/gu, ' ').trim() : ''
  return [...name].slice(0, 20).join('') || 'Player'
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
    const { player_id, player_name, score } = await request.json()
    const name = cleanName(player_name)
    if (typeof player_id === 'string') {
      // A best score keeps the name it was earned under.
      this.sql.exec('UPDATE scores SET player_name = ?, score = ?, updated_at = ? WHERE id = ? AND score < ?',
        name, score, Date.now(), player_id, score)
      const [row] = this.sql.exec('SELECT id, player_name, score FROM scores WHERE id = ?', player_id).toArray()
      if (row) return json(row)
    }
    const row = { id: crypto.randomUUID(), player_name: name, score }
    this.sql.exec('INSERT INTO scores VALUES (?, ?, ?, ?)', row.id, name, score, Date.now())
    return json(row, 201)
  }
}

export async function leaderboard(request, env) {
  let body
  if (request.method === 'POST') {
    // JSON keeps other sites' pages out: browsers ask first, and we refuse.
    if (!request.headers.get('content-type')?.startsWith('application/json')) return json({ error: 'Expected JSON' }, 415)
    const { success } = await env.SUBMISSIONS.limit({ key: request.headers.get('cf-connecting-ip') ?? 'local' })
    if (!success) return json({ error: 'Too many scores, try again in a minute' }, 429)
    if (Number(request.headers.get('content-length')) > 1024) return json({ error: 'Too large' }, 413)
    const score = await request.json().catch(() => null)
    if (!Number.isInteger(score?.score) || Math.abs(score.score) > MOST) {
      return json({ error: 'Expected a whole number score' }, 400)
    }
    body = JSON.stringify(score)
  } else if (request.method !== 'GET') {
    return new Response(null, { status: 405, headers: { Allow: 'GET, POST' } })
  }
  try {
    return await env.LEADERBOARD.getByName('v2').fetch(request.url, { method: request.method, body })
  } catch (error) {
    // The game shows this text to the player.
    console.error(error)
    return json({ error: 'The leaderboard is busy, try again later' }, 503)
  }
}
