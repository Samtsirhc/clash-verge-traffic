import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import { execFileSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'

export function publicManifest(manifest, release, config) {
  const tag = `traffic-v${config.version}`
  assert.equal(release.tag_name, tag)
  const result = structuredClone(manifest)
  for (const platform of Object.values(result.platforms)) {
    const asset = release.assets.find(
      (item) =>
        item.url === platform.url ||
        `https://github.com/${config.repository}/releases/download/${tag}/${encodeURIComponent(item.name)}` ===
          platform.url,
    )
    assert.ok(asset, 'Updater asset must belong to this release')
    assert.equal(
      asset.url,
      `https://api.github.com/repos/${config.repository}/releases/assets/${asset.id}`,
    )
    assert.equal(path.basename(asset.name), asset.name)
    assert.match(asset.name, /setup\.exe$/i)
    platform.url = `https://github.com/${config.repository}/releases/download/${tag}/${encodeURIComponent(asset.name)}`
  }
  return result
}

export function validateManifest(manifest, config, directory) {
  assert.equal(
    manifest.version,
    config.version,
    'Manifest version differs from source',
  )
  assert.ok(
    Object.keys(manifest.platforms).every((key) =>
      ['windows-x86_64', 'windows-x86_64-nsis'].includes(key),
    ),
  )
  assert.ok(manifest.platforms['windows-x86_64'])
  if (manifest.platforms['windows-x86_64-nsis'])
    assert.deepEqual(
      manifest.platforms['windows-x86_64-nsis'],
      manifest.platforms['windows-x86_64'],
    )
  const platform = manifest.platforms['windows-x86_64']
  const url = new URL(platform.url)
  assert.equal(url.origin, 'https://github.com')
  const prefix = `/${config.repository}/releases/download/traffic-v${config.version}/`
  assert.ok(
    url.pathname.startsWith(prefix),
    'Installer must belong to this exact release',
  )
  const name = decodeURIComponent(url.pathname.slice(prefix.length))
  assert.equal(path.basename(name), name)
  assert.match(name, /setup\.exe$/i)
  assert.equal(url.search, '')
  assert.equal(url.hash, '')
  assert.ok(fs.statSync(path.join(directory, name)).size > 1000000)
  const signature = fs
    .readFileSync(path.join(directory, name + '.sig'), 'utf8')
    .trim()
  assert.ok(signature.length > 80, 'Missing installer signature')
  assert.equal(
    platform.signature.trim(),
    signature,
    'Manifest signature differs from artifact',
  )
}

function check() {
  const config = JSON.parse(fs.readFileSync('traffic-release.json'))
  assert.match(config.version, /^\d+\.\d+\.\d+-traffic\.[1-9]\d*$/)
  assert.equal(config.upstreamTag, 'v' + config.version.split('-')[0])
  const pkg = JSON.parse(fs.readFileSync('package.json'))
  const tauri = JSON.parse(fs.readFileSync('src-tauri/tauri.conf.json'))
  const cargo = fs
    .readFileSync('src-tauri/Cargo.toml', 'utf8')
    .match(/^version = "([^"]+)"/m)?.[1]
  for (const version of [pkg.version, tauri.version, cargo])
    assert.equal(version, config.version)
  assert.deepEqual(tauri.plugins.updater.endpoints, [config.manifestUrl])
  assert.equal(
    config.manifestUrl,
    `https://github.com/${config.repository}/releases/latest/download/latest.json`,
  )
  assert.ok(tauri.plugins.updater.pubkey.length > 50)
  const base = JSON.parse(
    execFileSync(
      'git',
      ['show', config.upstreamTag + ':src-tauri/tauri.conf.json'],
      { encoding: 'utf8' },
    ),
  )
  assert.notEqual(
    tauri.plugins.updater.pubkey,
    base.plugins.updater.pubkey,
    'Must use the fork signing key',
  )
  const ref = process.env.GITHUB_REF
  if (ref?.startsWith('refs/tags/'))
    assert.equal(ref, 'refs/tags/traffic-v' + config.version)
  return config
}

if (
  process.argv[1] &&
  path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)
) {
  const config = check()
  if (['verify-assets', 'prepare-assets'].includes(process.argv[2])) {
    const directory = process.argv[3]
    const filename = path.join(directory, 'latest.json')
    let manifest = JSON.parse(fs.readFileSync(filename))
    if (process.argv[2] === 'prepare-assets')
      manifest = publicManifest(
        manifest,
        JSON.parse(fs.readFileSync(process.argv[4])),
        config,
      )
    validateManifest(manifest, config, directory)
    if (process.argv[2] === 'prepare-assets')
      fs.writeFileSync(filename, JSON.stringify(manifest, null, 2) + '\n')
  } else assert.equal(process.argv[2], 'check')
  console.log(`Traffic release ${config.version}: validated`)
}
