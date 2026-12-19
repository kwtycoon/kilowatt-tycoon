// This is the only part of the example sent to a browser alongside the game.
if (new URLSearchParams(location.search).has('network')) {
  if (window.wasmBindings) connectGame()
  else addEventListener('TrunkApplicationStarted', connectGame, { once: true })
}

function connectGame() {
  const game = window.wasmBindings
  let token, tick, cursor, timer
  let closed = false

  async function send(path, body) {
    const headers = { 'Content-Type': 'application/json' }
    if (token) headers['X-Tab'] = token
    const response = await fetch(path, {
      method: 'POST', headers, body, keepalive: path === '/leave', signal: AbortSignal.timeout(30_000),
    })
    if (!response.ok) throw new Error('Connection refused')
    if (response.status !== 204) return response.json()
  }

  function disconnect() {
    if (token) send('/leave', '{}').catch(() => {})
    token = undefined
    game.networkDisconnect()
  }

  async function update() {
    try {
      // Never overlap requests. Reuse the exact same batch if a response
      // is lost. After disconnect, start with a fresh tab and no old input.
      let message
      if (!token) {
        message = await send('/join', '{}')
        token = message.token
      } else {
        const intents = game.networkTakeIntents()
        const body = JSON.stringify({ tick, cursor, batch: intents && JSON.parse(intents) })
        try {
          message = await send('/poll', body)
        } catch (error) {
          if (closed || !intents) throw error
          message = await send('/poll', body)
        }
      }
      if (closed) return disconnect()
      if (message.snapshot) {
        game.networkSnapshot(message.snapshot, message.resync)
        const frame = JSON.parse(message.snapshot)
        tick = frame.tick
        cursor = frame.event_cursor
        game.networkPresent(tick)
      }
      game.networkControl(JSON.stringify(message.control))
      for (const { request, outcome } of message.replies) {
        game.networkOutcome(request, JSON.stringify(outcome))
      }
      timer = setTimeout(update, 100)
    } catch (error) {
      disconnect()
      if (closed) return
      console.warn('Rejoining local network', error)
      timer = setTimeout(update, 1000)
    }
  }

  addEventListener('pagehide', () => {
    closed = true
    clearTimeout(timer)
    disconnect()
  }, { once: true })
  update()
}
