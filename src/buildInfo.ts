import type { Snapshot } from './api'

// Only public build metadata belongs in an issue. Never copy the state, logs,
// model paths or machine identifiers, even when a diagnostic field is added.
export function buildLabel(build: Snapshot['build']) {
  const edition = { standard: '标准版', lite: 'Lite', custom: '自定义版' }[build.edition]
  const arch = build.arch === 'x86_64' ? 'x64' : build.arch === 'aarch64' ? 'ARM64' : build.arch
  const profile = build.debug ? '调试构建' : '发布构建'
  const revision =
    build.revision && /^[a-f0-9]{12}$/i.test(build.revision) ? '源码基线 ' + build.revision : '无提交信息'
  const label = 'v' + build.version + ' · ' + edition
  const text = ['拾序 · Sift ' + label, 'Windows ' + arch, profile, revision].join(' · ')
  return { label, text }
}
