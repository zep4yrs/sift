import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createHash } from 'node:crypto'

const read = (p) => readFileSync(new URL('../' + p, import.meta.url))
const pkg = JSON.parse(read('package.json'))
const lock = JSON.parse(read('package-lock.json'))
const app = JSON.parse(read('src-tauri/tauri.conf.json'))
const cargo = read('src-tauri/Cargo.toml').toString().split('[build-dependencies]')[0]
assert.match(pkg.version, /^\d+\.\d+\.\d+$/)
for (const value of [lock.version, lock.packages[''].version, app.version, cargo.match(/^version = "([^"]+)"/m)?.[1]]) {
  assert.equal(value, pkg.version)
}
for (const value of [pkg.license, lock.packages[''].license, app.bundle.license, cargo.match(/^license = "([^"]+)"/m)?.[1]]) {
  assert.equal(value, 'GPL-3.0-only')
}
assert.match(read('LICENSE').toString(), /Version 3, 29 June 2007/)
assert.ok(read('NOTICE.txt').toString().includes('/tree/v' + app.version))
const models = {
  'bge-zh-q8.onnx': '15b717c382bcb518ba457b93ea6850ede7f4f1cd8937454aa06972366cd19bcc',
  'ppocr-det.onnx': 'cd78e461cef508ebec9b179379d38e6fccb224a1d3d4934737f23370b79e9e23',
  'ppocr-rec.onnx': '9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6',
}
for (const [name, sha256] of Object.entries(models)) {
  assert.equal(createHash('sha256').update(read('src-tauri/models/' + name)).digest('hex'), sha256, name)
}
const pack = 'Sift-GLM-OCR-' + app.version + '-Q8-CPU.zip'
const installer = read('src-tauri/src/model_install.rs').toString()
const checksums = read('docs/releases/' + app.version + '/SHA256SUMS.txt').toString()
const entry = checksums.split(/\r?\n/).find((line) => line.endsWith('  ' + pack))
assert.ok(entry && /^[a-f0-9]{64}  /.test(entry), 'Missing optional model release checksum')
assert.ok(installer.includes('const SHA: &str = "' + entry.slice(0, 64) + '";'), 'Model installer and release checksums differ')
for (const prefix of ['/feng-qiao/sift/-/releases/download/', '/zep4yrs/sift/releases/download/']) {
  assert.ok(installer.includes(prefix + 'v' + app.version + '/' + pack), 'Stale model mirror')
}
console.log('Sift', app.version, '· GPL-3.0-only · bundled model checks passed')
