// Build the browser workbench module.
//
// The crate is a standalone Cargo workspace. The script resolves the
// wasm-bindgen CLI version from the crate's lock file, installs it once into
// `.tools/` and runs the wasm-bindgen output step.
//
// Usage: node scripts/build-wasm.mjs [--force]

import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const repoRoot = resolve(here, '..')

const TARGET = 'wasm32-unknown-unknown'
const CRATES = [
  { name: 'kogwistar-wasm-workbench', dir: 'crates/kogwistar-wasm-workbench', out: 'browser/pkg' },
  { name: 'kogwistar-wasm-audit', dir: 'crates/kogwistar-wasm-audit', out: 'browser/pkg' },
]

function run(command, args, options = {}) {
  execFileSync(command, args, { stdio: 'inherit', cwd: repoRoot, ...options })
}

function lockFileFor(crateDir) {
  const path = join(repoRoot, crateDir, 'Cargo.lock')
  return existsSync(path) ? readFileSync(path, 'utf8') : ''
}

function bindgenVersion(crateDir) {
  const lock = lockFileFor(crateDir)
  // The line ending depends on the checkout: a Windows clone has CRLF.
  const match = lock.match(/name = "wasm-bindgen"\r?\nversion = "([^"]+)"/)
  if (!match) throw new Error(`cannot resolve the wasm-bindgen version from ${crateDir}/Cargo.lock`)
  return match[1]
}

function bindgenExe(version) {
  const root = join(repoRoot, '.tools', `wasm-bindgen-${version}`)
  const exe = process.platform === 'win32' ? join(root, 'bin', 'wasm-bindgen.exe') : join(root, 'bin', 'wasm-bindgen')
  if (!existsSync(exe)) {
    console.log(`installing wasm-bindgen-cli ${version} into ${root}`)
    run('cargo', ['install', '--root', root, '--version', version, 'wasm-bindgen-cli'])
  }
  return exe
}

for (const crate of CRATES) {
  const crateDir = join(repoRoot, crate.dir)
  console.log(`building ${crate.name} for ${TARGET}`)
  run('cargo', ['build', '--manifest-path', join(crateDir, 'Cargo.toml'), '--target', TARGET])

  // The wasm-bindgen CLI has to match the wasm-bindgen library version that
  // cargo just compiled, so the lock file is resolved after the build.
  const version = bindgenVersion(crate.dir)
  const bindgen = bindgenExe(version)

  const wasm = join(crateDir, 'target', TARGET, 'debug', `${crate.name.replaceAll('-', '_')}.wasm`)
  if (!existsSync(wasm)) throw new Error(`cargo did not produce ${wasm}`)
  run(bindgen, [wasm, '--out-dir', join(crateDir, crate.out), '--target', 'web'], { cwd: crateDir })
  console.log(`built ${crate.name}`)
}
