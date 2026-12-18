// Bundle this module into your host or extension. Fetch a fresh snapshot
// on each ready. A new document and a new request ID supersede old reads.
export function mountSite(frame, gameURL, current, onEvent = () => {}) {
  const game = new URL(gameURL)
  if (game.origin === 'null' || window.location.origin === 'null') throw Error('Expected a game and host origin')
  game.hash = new URLSearchParams({ embed: window.location.origin })
  let request, generation = 0
  async function open(event) {
    if (event.source !== frame.contentWindow || event.origin !== game.origin) return
    const data = event.data
    if (data?.type !== 'kwt:ready') {
      if (request && data?.request_id === request && data.contract_version === 1 &&
          ['kwt:accepted', 'kwt:started', 'kwt:error'].includes(data.type)) {
        if (data.type !== 'kwt:accepted') {
          request = undefined
          generation++
        }
        onEvent(data)
      }
      return
    }
    const run = ++generation
    request = data.request_id
    if (data.contract_version !== 1 || typeof request !== 'string' || !request) {
      request = undefined
      onEvent({ type: 'kwt:error', code: 'UNSUPPORTED_VERSION', field: '/contract_version',
        contract_version: 1, request_id: data.request_id ?? '' })
      return
    }
    onEvent(data)
    const message = { type: 'kwt:open', contract_version: 1, request_id: request }
    try {
      const site = await current()
      if (run === generation) frame.contentWindow?.postMessage({ ...message, site }, game.origin)
    } catch {
      // The worker's error might contain credentials or upstream details.
      if (run === generation) frame.contentWindow?.postMessage({ ...message, site: null }, game.origin)
    }
  }
  window.addEventListener('message', open)
  frame.src = game.href
  return {
    close() {
      generation++
      request = undefined
      window.removeEventListener('message', open)
      frame.remove()
    },
  }
}
