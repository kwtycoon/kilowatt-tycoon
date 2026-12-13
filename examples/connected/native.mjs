// Loopback bridge to the native game_host example. The Rust process owns
// the only company and timer. The private pipe is never a browser route.
import { spawn } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { once } from 'node:events'
import { resolve } from 'node:path'
import { createInterface } from 'node:readline'
import { pathToFileURL } from 'node:url'
import { serve } from './serve.mjs'

export async function serveNative(directory, executable) {
  const child = spawn(resolve(executable), [], { stdio: ['pipe', 'pipe', 'inherit'] })
  await once(child, 'spawn')
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]()
  let server
  child.once('close', () => {
    if (server?.listening) server.close()
  })
  child.stdin.on('error', () => child.kill())

  // One ordered request and response at a time. A rejected request must
  // never consume the next tab's answer or prevent another poll.
  let tail = Promise.resolve()
  function call(message) {
    const next = tail.then(async () => {
      if (!child.stdin.writable) throw new Error('Native host closed')
      child.stdin.write(JSON.stringify(message) + '\n')
      const { value, done } = await lines.next()
      if (done) throw new Error('Native host closed')
      const result = JSON.parse(value)
      if ('Err' in result) throw new Error(result.Err)
      return result.Ok
    })
    tail = next.catch(() => {})
    return next
  }

  const host = {
    compatibility: () => call('compatibility'),
    async join() {
      const token = randomUUID()
      await call({ join: { token } })
      return token
    },
    poll: (token, now, request) => call({ poll: { token, request } }),
    leave: token => call({ leave: { token } }),
  }
  try {
    server = await serve(directory, { host })
    server.once('close', () => child.stdin.end())
    return server
  } catch (error) {
    child.stdin.end()
    throw error
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [, , directory, executable] = process.argv
  if (!directory || !executable) throw new Error('Pass the public game directory and game_host executable')
  const server = await serveNative(directory, executable)
  console.log('Open two tabs at http://127.0.0.1:' + server.address().port + '/?network')
  process.once('SIGINT', () => server.close())
}
