import assert from 'node:assert/strict'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import test from 'node:test'
import { validateManifest } from './traffic-release.mjs'

test('release gate rejects upstream installers and mismatched signatures or revisions', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'traffic-manifest-'))
  try {
    const config = { repository: 'example/traffic', version: '2.5.5-traffic.2' }
    const name = 'Traffic_x64-setup.exe'
    fs.writeFileSync(path.join(dir, name), Buffer.alloc(1000001))
    fs.writeFileSync(path.join(dir, name + '.sig'), 'x'.repeat(100))
    const manifest = {
      version: config.version,
      platforms: {
        'windows-x86_64': {
          url: `https://github.com/example/traffic/releases/download/traffic-v${config.version}/${name}`,
          signature: 'x'.repeat(100),
        },
      },
    }
    validateManifest(manifest, config, dir)
    const wrongVersion = structuredClone(manifest)
    wrongVersion.version = '2.5.5-traffic.1'
    assert.throws(() => validateManifest(wrongVersion, config, dir))
    const upstream = structuredClone(manifest)
    upstream.platforms['windows-x86_64'].url = manifest.platforms[
      'windows-x86_64'
    ].url.replace('example/traffic', 'clash-verge-rev/clash-verge-rev')
    assert.throws(() => validateManifest(upstream, config, dir))
    const unsigned = structuredClone(manifest)
    unsigned.platforms['windows-x86_64'].signature = ''
    assert.throws(() => validateManifest(unsigned, config, dir))
  } finally {
    fs.unlinkSync(path.join(dir, 'Traffic_x64-setup.exe'))
    fs.unlinkSync(path.join(dir, 'Traffic_x64-setup.exe.sig'))
    fs.rmdirSync(dir)
  }
})
