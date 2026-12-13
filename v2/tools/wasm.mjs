import { execFileSync } from 'node:child_process';

const release = process.argv.includes('--release');
const target = 'wasm32-unknown-unknown';
const profile = release ? 'release' : 'debug';

const options = { stdio: 'inherit' };
execFileSync('cargo', [
  'build', '--locked', '--lib', '--manifest-path', 'sim/Cargo.toml',
  '--target', target, '--target-dir', 'sim/target',
  ...(release ? ['--release'] : []),
], options);
execFileSync('wasm-bindgen', [
  `sim/target/${target}/${profile}/kwtycoon_sim.wasm`,
  '--target', 'web', '--out-dir', 'pkg', '--out-name', 'sim',
], options);
