import type { Snapshot } from './api'

type HomeState = Pick<Snapshot, 'active' | 'guide' | 'autoSort' | 'paused' | 'notices' | 'lab' | 'indexing'>

// One place below the ring. A dismissed tutorial can never hide a real failure.
export function homeActivity(s: HomeState) {
  const { guide, autoSort: auto } = s
  if (!s.active) return 'example'
  if (auto?.halt || s.paused) return 'automatic'
  if (guide.step === 'conflict') return 'recovery'
  const task =
    auto &&
    (auto.items.length > 0 ||
      ['writing', 'waiting', 'checking', 'blocked', 'conflict', 'stopped'].includes(auto.focus.kind))
  const teaching = !guide.dismissed && guide.step !== 'yield' && !s.notices.length
  // The lab is pre-populated with review samples before the first download.
  if (teaching && s.lab && guide.step === 'lab_download') return 'guide'
  if (task) return 'automatic'
  if (s.indexing.phase !== 'idle') return 'index'
  if (
    teaching &&
    (auto?.focus.kind !== 'scope' ||
      guide.step === 'preview_old' ||
      guide.step === 'archived' ||
      guide.step === 'restored')
  )
    return 'guide'
  return 'automatic'
}

export function waitLabel(seconds: number) {
  return seconds >= 60 && seconds % 60 === 0 ? seconds / 60 + ' 分钟' : seconds + ' 秒'
}
