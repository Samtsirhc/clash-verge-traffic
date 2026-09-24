import fs from 'node:fs'
import { execFileSync, spawnSync } from 'node:child_process'

const config = JSON.parse(fs.readFileSync('traffic-release.json'))
const repository = process.env.GITHUB_REPOSITORY
if (repository !== config.repository)
  throw new Error('Unexpected sync repository')
const gh = (...args) => execFileSync('gh', args, { encoding: 'utf8' }).trim()
const git = (...args) => execFileSync('git', args, { encoding: 'utf8' }).trim()
const release = JSON.parse(
  gh('api', `repos/${config.upstream}/releases/latest`),
)
const tag = release.tag_name
if (!/^v\d+\.\d+\.\d+$/.test(tag) || release.prerelease || release.draft)
  throw new Error('Expected stable upstream release')
if (tag === config.upstreamTag) {
  console.log('Upstream is already integrated')
  process.exit(0)
}
const branch = `sync/upstream-${tag}`
const reviewTitle = `Review upstream update: ${tag}`
const existing = JSON.parse(
  gh(
    'issue',
    'list',
    '--repo',
    repository,
    '--search',
    reviewTitle + ' in:title',
    '--state',
    'all',
    '--json',
    'title',
  ),
)
if (existing.some((issue) => issue.title === reviewTitle)) {
  console.log('Upstream review already exists')
  process.exit(0)
}
git('config', 'user.name', 'github-actions[bot]')
git(
  'config',
  'user.email',
  '41898282+github-actions[bot]@users.noreply.github.com',
)
git(
  'fetch',
  `https://github.com/${config.upstream}.git`,
  `refs/tags/${tag}:refs/tags/${tag}`,
)
git('checkout', '-b', branch)
function setVersion(version) {
  for (const filename of ['package.json', 'src-tauri/tauri.conf.json']) {
    const value = JSON.parse(fs.readFileSync(filename))
    value.version = version
    fs.writeFileSync(filename, JSON.stringify(value, null, 2) + '\n')
  }
  const cargo = fs
    .readFileSync('src-tauri/Cargo.toml', 'utf8')
    .replace(/^version = "[^"]+"/m, `version = "${version}"`)
  fs.writeFileSync('src-tauri/Cargo.toml', cargo)
  const lock = fs
    .readFileSync('Cargo.lock', 'utf8')
    .replace(
      /(\[\[package\]\]\r?\nname = "clash-verge"\r?\nversion = ")[^"]+/,
      `$1${version}`,
    )
  fs.writeFileSync('Cargo.lock', lock)
}
// Match upstream's unchanged version fields before merging; restore the traffic version afterwards.
setVersion(config.upstreamTag.slice(1))
git(
  'add',
  'package.json',
  'src-tauri/tauri.conf.json',
  'src-tauri/Cargo.toml',
  'Cargo.lock',
)
git(
  '-c',
  'core.hooksPath=/dev/null',
  'commit',
  '-m',
  'chore(sync): prepare upstream version fields',
)
const merge = spawnSync(
  'git',
  ['-c', 'core.hooksPath=/dev/null', 'merge', '--no-edit', tag],
  { encoding: 'utf8' },
)
if (merge.status !== 0) {
  const files = git('diff', '--name-only', '--diff-filter=U')
  git('merge', '--abort')
  const title = `Traffic update needs merge resolution: ${tag}`
  const issues = JSON.parse(
    gh(
      'issue',
      'list',
      '--repo',
      repository,
      '--search',
      title + ' in:title',
      '--state',
      'all',
      '--json',
      'title',
    ),
  )
  if (!issues.some((issue) => issue.title === title)) {
    const body = `Upstream ${tag} could not be merged automatically. Resolve the listed conflicts, retain the traffic updater endpoint and signing key, and run Traffic CI before releasing. No update was published.\n\n${files}\n`
    fs.writeFileSync('sync-issue.txt', body)
    gh(
      'issue',
      'create',
      '--repo',
      repository,
      '--title',
      title,
      '--body-file',
      'sync-issue.txt',
    )
  }
  console.log('Merge requires review; no update was published')
  process.exit(0)
}
config.upstreamTag = tag
config.version = tag.slice(1) + '-traffic.1'
setVersion(config.version)
fs.writeFileSync('traffic-release.json', JSON.stringify(config, null, 2) + '\n')
execFileSync(process.execPath, ['scripts/traffic-release.mjs', 'check'], {
  stdio: 'inherit',
})
git(
  'add',
  'package.json',
  'src-tauri/tauri.conf.json',
  'src-tauri/Cargo.toml',
  'Cargo.lock',
  'traffic-release.json',
)
git(
  '-c',
  'core.hooksPath=/dev/null',
  'commit',
  '-m',
  `chore(traffic): prepare ${config.version}`,
)
git('push', 'origin', `HEAD:refs/heads/${branch}`)
fs.writeFileSync(
  'sync-review.txt',
  `Upstream ${tag} is merged into branch ${branch}. Review the diff and CI results before publishing traffic-v${config.version}. The update channel has not changed.\n\nCompare and open a pull request: https://github.com/${repository}/compare/traffic...${branch}\n\nAutomated by Traffic Upstream Sync.\n`,
)
gh(
  'issue',
  'create',
  '--repo',
  repository,
  '--title',
  reviewTitle,
  '--body-file',
  'sync-review.txt',
)
gh('workflow', 'run', 'traffic-ci.yml', '--repo', repository, '--ref', branch)
