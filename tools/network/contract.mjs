// Build-time only. The installed package needs no npm dependencies.
// Regenerate the schema from the public Rust types with tests/host_contract.rs.
import assert from 'node:assert/strict'
import { readFile, writeFile } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { join } from 'node:path'

const require = createRequire(new URL('../../v2/package.json', import.meta.url))
const { compile } = require('json-schema-to-typescript')

function pascal(value) {
  if (/^[A-Z]/.test(value) && !/^[A-Z0-9_]+$/.test(value)) return value
  return value.toLowerCase().split('_').map(part => part[0].toUpperCase() + part.slice(1)).join('')
}

// Schemars splits individually documented variants out of a single enum.
// Under TrafficProfile the custom settings object is a type, not a literal.
function literals(schema) {
  if (schema.enum) return schema.enum
  if (typeof schema.const === 'string') return [schema.const]
  return (schema.oneOf ?? []).flatMap(literals)
}

function valuesFor(schema) {
  const data = schema['x-kwt']
  const tables = new Map()
  function table(name, values, key = pascal) {
    const entries = Object.fromEntries(values.map(value => [key(value), value]))
    assert.ok(values.length && Object.keys(entries).length === values.length, 'Missing or duplicate constants for ' + name)
    for (const member of Object.keys(entries)) assert.match(member, /^[A-Z][a-zA-Z0-9]*$/)
    tables.set(name, entries)
  }
  for (const [name, definition] of Object.entries(schema.definitions)) {
    const values = literals(definition)
    if (values.length && name !== 'OcppVersion') table(name, values)
  }
  for (const [name, tag] of Object.entries({ Action: 'kind', PlayerInput: 'kind', Operation: 'kind', Order: 'order' })) {
    table(name + 'Kind', schema.definitions[name].oneOf.map(variant => variant.properties[tag].const))
  }
  const { ocpp, ocpi, openadr } = data
  for (const [name, mapping] of [['OcppMessageType', data.ocpp_message_type], ['OcpiStatus', ocpi.status]]) {
    const entries = Object.entries(mapping)
    table(name, entries.map(([, value]) => value), value => pascal(entries.find(([, n]) => n === value)[0]))
  }
  table('OcpiCommand', ocpi.commands)
  assert.deepEqual(ocpp.map(v => v.protocol), literals(schema.definitions.OcppVersion))
  table('OcppVersion', ocpp.map(v => v.protocol), protocol => ocpp.find(v => v.protocol === protocol).name)
  table('OcppAction', [...new Set(ocpp.flatMap(v => v.actions))].sort())
  table('OcppMeasurand', data.ocpp_measurands, value => value.replaceAll('.', ''))
  table('OpenAdrVersion', [openadr.version], version => 'V' + version.replaceAll('.', ''))
  table('OpenAdrPath', openadr.paths)
  table('OpenAdrQuery', openadr.query, value => value === 'programID' ? 'ProgramId' : pascal(value))
  table('OcpiVersion', [ocpi.version], version => 'V' + version.replaceAll('.', ''))
  table('OcpiModule', ocpi.endpoints.map(([name]) => name),
    name => name === 'chargingprofiles' ? 'ChargingProfiles' : pascal(name))
  return tables
}

export async function buildContract(root, manifest) {
  const source = await readFile(new URL('../../spec/embedding.schema.json', import.meta.url), 'utf8')
  const schema = JSON.parse(source)
  const data = schema['x-kwt']
  const tables = valuesFor(schema)
  // Reject a site list or protocol contract from a different guest.
  assert.equal(data.interface, manifest.interface)
  assert.equal(data.tick_hz, manifest.tick_hz)
  assert.equal(data.max_requests, schema.definitions.Batch.properties.requests.maxItems)
  assert.deepEqual(Object.values(tables.get('Layout')).sort(), Object.keys(manifest.layout_revisions).sort())
  assert.deepEqual(Object.values(tables.get('OcppVersion')), manifest.protocols.ocpp)
  assert.equal(data.ocpi.version, manifest.protocols.ocpi)
  assert.equal(data.openadr.version, manifest.protocols.openadr)

  const header = '// Generated from embedding.schema.json. Edit the Rust types and regenerate.'
  const js = [header]
  // A default is an annotation, not a type restriction. Inferring from
  // "realistic" would remove the custom object from the TrafficProfile union.
  const declarations = JSON.parse(source, (key, value) => key === 'default' ? undefined : value)
  const types = [await compile(declarations, 'PollRequest', {
    bannerComment: header, unreachableDefinitions: true, maxItems: 24,
    style: { semi: false, singleQuote: true },
  })]
  for (const [name, values] of tables) {
    js.push('export const ' + name + ' = Object.freeze(' + JSON.stringify(values, null, 2) + ')')
    types.push('export declare const ' + name + ': {')
    for (const [member, value] of Object.entries(values)) {
      types.push('  readonly ' + member + ': ' + JSON.stringify(value))
    }
    types.push('}')
    if (!schema.definitions[name]) {
      types.push('export type ' + name + ' = (typeof ' + name + ')[keyof typeof ' + name + ']')
    }
  }
  const locations = data.campaign_locations
  assert.deepEqual(locations.map(entry => entry.id), Object.values(tables.get('CampaignLocation')))
  assert.deepEqual(locations.flatMap(entry => entry.layouts).sort(), Object.values(tables.get('Layout')).sort(),
    'Every supported layout must belong to exactly one campaign location')
  js.push('export const LOCATION_INFO = Object.freeze({')
  for (const { id, name, layouts } of locations) {
    js.push('  ' + JSON.stringify(id) + ': Object.freeze({ name: ' + JSON.stringify(name) +
      ', layouts: Object.freeze(' + JSON.stringify(layouts) + ') }),')
  }
  js.push('})')
  types.push('/** An empty layouts list denotes a campaign-only location. */',
    'export declare const LOCATION_INFO: {',
    '  readonly [location in CampaignLocation]: { readonly name: string, readonly layouts: readonly Layout[] }',
    '}')
  const hostActions = [...new Set(data.ocpp.flatMap(v => {
    for (const action of v.host_actions) assert.ok(v.actions.includes(action))
    return v.host_actions
  }))].sort()
  types.push('export type OcppHostAction = ' + hostActions.map(action => JSON.stringify(action)).join(' | '))
  for (const [name, value] of Object.entries({
    OCPP_MAX_STACK_LEVEL: data.ocpp_max_stack_level, OCPP_MAX_PROFILES: data.ocpp_max_profiles,
    RESTART_TICKS: data.restart_ticks, EVENT_HISTORY: data.event_history, OPEN_ADR_PAGE_SIZE: data.openadr.page,
    TICK_HZ: data.tick_hz, MAX_REQUESTS: data.max_requests, INTERFACE_VERSION: data.interface,
  })) {
    assert.ok(Number.isSafeInteger(value) && value > 0)
    js.push('export const ' + name + ' = ' + value)
    types.push('export declare const ' + name + ': ' + value)
  }
  await writeFile(join(root, 'contract.mjs'), js.join('\n') + '\n')
  await writeFile(join(root, 'contract.d.mts'), types.join('\n') + '\n')
  await writeFile(join(root, 'embedding.schema.json'), source)
}
