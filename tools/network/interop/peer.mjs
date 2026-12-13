// Control a local, third-party peer. No production endpoint or secret is read.
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { createInterface } from 'node:readline'

export class Peer {
  constructor(program, ...args) {
    this.process = spawn(program, args, { stdio: ['pipe', 'pipe', 'inherit'] })
    this.lines = createInterface({ input: this.process.stdout })[Symbol.asyncIterator]()
    this.exit = once(this.process, 'exit')
  }

  async read() {
    const timer = setTimeout(() => this.process.kill(), 20000)
    try {
      const { done, value } = await this.lines.next()
      if (done) throw new Error('Independent peer stopped or timed out')
      return JSON.parse(value)
    } finally {
      clearTimeout(timer)
    }
  }

  async call(input) {
    this.process.stdin.write(JSON.stringify(input) + '\n')
    return this.read()
  }

  async close() {
    this.process.stdin.end()
    const timer = setTimeout(() => this.process.kill(), 5000)
    const [status] = await this.exit
    clearTimeout(timer)
    if (status !== 0) throw new Error('Independent peer exited with status ' + status)
  }
}
