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
    if (path === '/join' && response.status === 409) {
      // Retrying the same incompatible build cannot fix it. Surface the
      // mismatch even when the game is waiting for its first snapshot.
      closed = true
      const error = document.createElement('div')
      error.setAttribute('role', 'alert')
      error.style.cssText = 'position:fixed;inset:0;z-index:2147483647;padding:3rem;background:#172332;color:white'
      error.textContent = await response.text()
      document.body.append(error)
      throw new Error(error.textContent)
    }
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
        message = await send('/join', game.networkCompatibility?.() ?? '{}')
        token = message.token
      } else {
        const intents = game.networkTakeIntents()
        const body = JSON.stringify({ tick, cursor, batch: intents && JSON.parse(intents) })
        try {
          message = await send('/poll', body)
        } catch (error) {
          // Rendering the first scene can delay a read past its deadline.
          // Keep the session and cursor for one retry, just as for a lost
          // command reply. A refused observation still requires a rejoin.
          const timedOut = error.name === 'TimeoutError' || error.name === 'AbortError'
          if (closed || (!intents && !timedOut)) throw error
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
      if (message.save_status) game.networkSaveStatus(JSON.stringify(message.save_status))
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
  // The bindings can load well before the first playable frame. A custom
  // page without the game launcher can start polling as soon as it attaches.
  Promise.resolve(window.kwGameReady).then(() => {
    if (!closed) update()
  })
}
