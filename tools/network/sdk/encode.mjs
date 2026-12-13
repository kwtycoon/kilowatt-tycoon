// Refuse lossy JSON at the host boundary. For example, NaN becomes null
// under ordinary JSON.stringify, which could clear a power limit.
export function encode(value) {
  const text = JSON.stringify(value, (key, item) => {
    if (typeof item === 'number' &&
        (!Number.isFinite(item) || (Number.isInteger(item) && !Number.isSafeInteger(item)))) {
      throw new RangeError('Expected a finite number or safe integer at ' + key)
    }
    return item
  })
  if (text === undefined) throw new TypeError('Expected JSON data')
  return text
}
