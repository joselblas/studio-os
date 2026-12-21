#!/usr/bin/env node
/**
 * Vendor the AI Core OS Rust crates into src-tauri/vendor/ai-core.
 *
 * Why: the crates used to be path dependencies outside this repository
 * (../../ai-core-os), so a fresh clone or CI could not build. The vendored copy
 * is part of this repo, pinned to one ai-core-os commit, and verifiable.
 *
 *   node scripts/sync-ai-core.mjs <path-to-ai-core-os>   copy from a clean checkout
 *   node scripts/sync-ai-core.mjs --check                verify the vendored files
 *
 * Sync refuses to run when the crates in the source checkout have uncommitted
 * changes: the recorded commit must describe exactly what was copied.
 */

import { createHash } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { dirname, join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const vendorDir = join(root, 'src-tauri', 'vendor', 'ai-core')
const manifestPath = join(vendorDir, 'VENDOR.json')

// Crates this repo declares. napi and pyo3 are bindings for other hosts.
const CRATES = ['contracts', 'settings', 'execution', 'workspace', 'approvals']

function sha256(path) {
  return createHash('sha256').update(readFileSync(path)).digest('hex')
}

function walk(dir) {
  const out = []
  for (const name of readdirSync(dir)) {
    const p = join(dir, name)
    if (statSync(p).isDirectory()) out.push(...walk(p))
    else out.push(p)
  }
  return out.sort()
}

function git(cwd, ...args) {
  return execFileSync('git', args, { cwd, encoding: 'utf8' }).trim()
}

function check() {
  if (!existsSync(manifestPath)) fail('No VENDOR.json: run the sync first.')
  const manifest = JSON.parse(readFileSync(manifestPath, 'utf8'))
  const actual = Object.fromEntries(
    walk(join(vendorDir, 'rust')).map((p) => [relative(vendorDir, p), sha256(p)]),
  )
  const problems = []
  for (const [file, hash] of Object.entries(manifest.files)) {
    if (!actual[file]) problems.push(`missing  ${file}`)
    else if (actual[file] !== hash) problems.push(`modified ${file}`)
  }
  for (const file of Object.keys(actual)) {
    if (!manifest.files[file]) problems.push(`unlisted ${file}`)
  }
  if (problems.length) fail(`Vendored ai-core does not match VENDOR.json:\n  ${problems.join('\n  ')}`)
  console.log(`ai-core vendor OK: ${Object.keys(manifest.files).length} files from ai-core-os ${manifest.commit.slice(0, 10)}`)
}

function sync(source) {
  const src = resolve(source)
  if (!existsSync(join(src, 'rust', 'Cargo.toml'))) fail(`${src} is not an ai-core-os checkout`)

  const paths = ['rust/Cargo.toml', ...CRATES.map((c) => `rust/${c}`)]
  const dirty = git(src, 'status', '--porcelain', '--', ...paths)
  if (dirty) fail(`Uncommitted changes in the crates to vendor:\n${dirty}\nCommit them first so the pinned commit is accurate.`)
  const commit = git(src, 'rev-parse', 'HEAD')

  rmSync(vendorDir, { recursive: true, force: true })
  mkdirSync(join(vendorDir, 'rust'), { recursive: true })

  for (const crate of CRATES) {
    cpSync(join(src, 'rust', crate), join(vendorDir, 'rust', crate), {
      recursive: true,
      filter: (p) => !p.split('/').includes('target'),
    })
  }

  // Workspace root without the members that are not vendored.
  const rootToml = readFileSync(join(src, 'rust', 'Cargo.toml'), 'utf8').replace(
    /members\s*=\s*\[[^\]]*\]/,
    `members = [\n${CRATES.map((c) => `    "${c}",`).join('\n')}\n]`,
  )
  writeFileSync(join(vendorDir, 'rust', 'Cargo.toml'), rootToml)

  const files = Object.fromEntries(
    walk(join(vendorDir, 'rust')).map((p) => [relative(vendorDir, p), sha256(p)]),
  )
  writeFileSync(
    manifestPath,
    JSON.stringify({ source: 'ai-core-os', commit, crates: CRATES, files }, null, 2) + '\n',
  )
  console.log(`Vendored ${Object.keys(files).length} files from ai-core-os ${commit.slice(0, 10)}`)
}

function fail(message) {
  console.error(message)
  process.exit(1)
}

const arg = process.argv[2]
if (!arg) fail('Usage: sync-ai-core.mjs <path-to-ai-core-os> | --check')
if (arg === '--check') check()
else sync(arg)
