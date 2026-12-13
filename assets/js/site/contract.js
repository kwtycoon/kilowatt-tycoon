// The only details sent on failure are a fixed code and a JSON Pointer.
// Never forward exception text, tokens or a copy of the supplied snapshot.
export const VERSION = 1
export class SiteError extends Error {
  constructor(code, field = '', message = code) {
    super(message)
    this.code = code
    this.field = field
  }
}

export function record(value, field = '') {
  if (!value || typeof value !== 'object' || Array.isArray(value) ||
      ![Object.prototype, null].includes(Object.getPrototypeOf(value))) {
    throw new SiteError('INVALID_SNAPSHOT', field, 'Expected an object')
  }
  return value
}

export function id(value, field = '') {
  if (typeof value !== 'string' || !value.trim()) {
    throw new SiteError('INVALID_ID', field, 'Missing identifier')
  }
  return value.toUpperCase()
}

export function number(value, field, positive = false) {
  if (value == null && !positive) return null
  if (!Number.isFinite(value) || !Number.isFinite(Math.fround(value)) || value < 0 ||
      (positive && Math.fround(value) === 0)) {
    throw new SiteError('INVALID_NUMBER', field, 'Invalid measurement')
  }
  return value
}

// Require an explicit offset. Host and game can be in different time zones.
export function time(value, field) {
  const ms = typeof value === 'string' && /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?(?:Z|[+-]\d\d:\d\d)$/i.test(value)
    ? Date.parse(value) : NaN
  if (!Number.isFinite(ms)) throw new SiteError('INVALID_TIME', field, 'Invalid timestamp')
  return ms
}

export function pointer(base, key) {
  return base + '/' + String(key).replaceAll('~', '~0').replaceAll('/', '~1')
}

// The local adapter uses Maps. The browser receives JSON dictionaries.
export function keyed(values = {}, field) {
  const result = new Map()
  for (const [key, value] of values instanceof Map ? values : Object.entries(record(values, field))) {
    const path = pointer(field, key)
    const normalized = id(key, path)
    if (result.has(normalized)) throw new SiteError('DUPLICATE_ID', path, 'Duplicate identifier')
    result.set(normalized, { value, path })
  }
  return result
}
