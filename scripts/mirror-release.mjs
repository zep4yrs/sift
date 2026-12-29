// Only publish artifacts whose SHA-256 is pinned in the tagged source tree.
// The cloud runner never executes the binaries it downloads.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { createReadStream, createWriteStream } from 'node:fs'
import { copyFile, mkdir, readFile, rename, writeFile } from 'node:fs/promises'
import { pipeline } from 'node:stream/promises'
import { setTimeout as wait } from 'node:timers/promises'
import { join } from 'node:path'

const { version } = JSON.parse(await readFile('package.json', 'utf8'))
const mode = process.argv[2]
assert.match(version, /^\d+\.\d+\.\d+$/)
assert.ok(['check', 'prepare', 'desktop', 'vision'].includes(mode))
const tag = 'v' + version
const source = join('docs/releases', version)
const manifest = join(source, 'SHA256SUMS.txt')
const rows = (await readFile(manifest, 'utf8')).trim().split(/\r?\n/).map((line) => {
  const match = /^([a-f0-9]{64})  (Sift-[\w.-]+\.(?:exe|zip|mp4))$/.exec(line)
  assert.ok(match, 'Invalid release entry')
  return { digest: match[1], name: match[2] }
})
const expected = ['Windows-x64-setup.exe', 'Windows-x64-portable.zip',
  'Lite-Windows-x64-setup.exe', 'Lite-Windows-x64-portable.zip',
  'auto-sort.mp4', 'group-review.mp4'].map((name) => 'Sift-' + version + '-' + name)
expected.push('Sift-GLM-OCR-' + version + '-Q8-CPU.zip')
assert.deepEqual(rows.map((item) => item.name).sort(), expected.sort())
const notes = await readFile(join(source, 'README.md'), 'utf8')
assert.ok(notes.includes('tree/' + tag))
if (mode === 'check') {
  console.log(tag, '· release manifest and notes checked')
  process.exit(0)
}

assert.equal(process.env.CNB_BRANCH, tag, 'Only mirror the tag matching package.json')
const folder = join('artifacts', mode)
await mkdir(folder, { recursive: true })
if (mode === 'prepare') {
  await writeFile('artifacts/release.md', notes)
  process.exit(0)
}
if (mode === 'desktop') await copyFile(manifest, join(folder, 'SHA256SUMS.txt'))
for (const { name, digest } of rows) {
  if (name.startsWith('Sift-GLM-') !== (mode === 'vision')) continue
  const file = join(folder, name)
  const url = 'https://github.com/zep4yrs/sift/releases/download/' + tag + '/' + name
  for (let attempt = 1; ; attempt++) {
    try {
      const response = await fetch(url, { signal: AbortSignal.timeout(900_000) })
      if (!response.ok || !response.body) throw new Error('HTTP ' + response.status)
      await pipeline(response.body, createWriteStream(file + '.partial'))
      const hash = createHash('sha256')
      for await (const chunk of createReadStream(file + '.partial')) hash.update(chunk)
      assert.equal(hash.digest('hex'), digest, name + ' SHA-256 mismatch')
      await rename(file + '.partial', file)
      console.log('Verified', name)
      break
    } catch (error) {
      if (attempt === 3 || error.code === 'ERR_ASSERTION') throw error
      console.warn(name, 'retry', attempt, error.message)
      await wait(3000 * attempt)
    }
  }
}
