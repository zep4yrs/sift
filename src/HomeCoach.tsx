import { useId, useLayoutEffect, useRef, useState } from 'react'
import { ArrowRight, X } from 'lucide-react'
import type { Snapshot } from './api'
import { waitLabel } from './homeStatus'

type Tip = { target: string; message: string }

function tipsFor({ guide, autoSort, draft }: Snapshot): Tip[] {
  switch (guide.step) {
    case 'welcome':
      return [
        {
          target: 'setup',
          message: draft ? '继续上次的设置，\n确认后才会启用。' : '选好文件夹后先预览，\n确认后才会启用。',
        },
        { target: 'sample', message: '拿不定主意？先试样本，\n不会动你的文件。' },
      ]
    case 'lab_download':
      return [{ target: 'download', message: '下载样本 004.pdf，\n看看它会被放到哪。' }]
    case 'preview_old':
      return [{ target: 'existing', message: '先看原名和去向，\n也可以保留原位。' }]
    case 'empty_inbox':
      return [
        { target: 'existing', message: '没有旧文件需要预览。' },
        {
          target: 'watch',
          message: autoSort?.scope.autoAllowed
            ? '新下载会先等 ' + waitLabel(autoSort.scope.graceSecs) + '，\n检查通过才会自动整理。'
            : '新下载留在原位，\n等你确认。',
        },
      ]
    default:
      return []
  }
}

// Non-modal. The real button stays clickable and keeps its place in the tab order.
export function HomeCoach({ s, dismiss }: { s: Snapshot; dismiss: () => void }) {
  const [index, next] = useState(0)
  const root = useRef<HTMLDivElement>(null)
  const description = useId()
  const tips = tipsFor(s)
  const tip = tips[index]
  const target = tip?.target
  const more = index + 1 < tips.length
  useLayoutEffect(() => {
    const layer = root.current
    const home = layer?.parentElement
    const button = home?.querySelector<HTMLElement>('[data-tip="' + target + '"]')
    const bubble = layer?.querySelector<HTMLElement>('.coach-bubble')
    if (!layer || !home || !button || !bubble) return
    button.setAttribute('aria-describedby', description)
    const position = () => {
      const base = home.getBoundingClientRect()
      const b = button.getBoundingClientRect()
      const mid = b.top + b.height / 2
      const ring = home.querySelector('.ring-canvas')?.getBoundingClientRect()
      const row = ring && mid < ring.top + ring.height / 2 ? 3 : 4
      const above = home.querySelector('.pos-' + row)?.getBoundingClientRect()
      const below = home.querySelector('.pos-' + (row + 1))?.getBoundingClientRect()
      const height = bubble.offsetHeight
      let top = mid - height / 2
      const inHub = !!button.closest('.hub')
      if (inHub && above && below) {
        top = Math.max(above.bottom + 4, Math.min(top, below.top - height - 4))
      }
      // The note sits beyond the painted arc. Only its thin leader crosses the ring.
      const edge = inHub && ring ? ring.right - ring.width * 0.025 : b.right + 21
      const left = Math.min(base.right - bubble.offsetWidth - 14, Math.max(b.right + 21, edge))
      const tipY = Math.max(10, Math.min(height - 10, mid - top))
      // The bubble can be pushed past a branch. The line must still meet the button.
      const dx = Math.max(0, left - b.right - 12)
      const dy = top + tipY - mid
      bubble.style.left = left - b.left + 'px'
      bubble.style.setProperty('--leader', Math.hypot(dx, dy) + 'px')
      bubble.style.setProperty('--angle', Math.atan2(dy, dx) + 'rad')
      Object.assign(layer.style, {
        left: b.left - base.left + 'px',
        top: b.top - base.top + 'px',
        width: b.width + 'px',
        height: b.height + 'px',
        visibility: 'visible',
      })
      bubble.style.top = top - b.top + 'px'
      bubble.style.setProperty('--tip-y', tipY + 'px')
    }
    const observer = new ResizeObserver(position)
    for (const element of [home, bubble, button]) observer.observe(element)
    const onAnimation = (event: AnimationEvent) => {
      if ((event.target as Element).contains(button) || (event.target as Element).matches('.spoke'))
        position()
    }
    home.addEventListener('animationend', onAnimation)
    position()
    return () => {
      observer.disconnect()
      home.removeEventListener('animationend', onAnimation)
      button.removeAttribute('aria-describedby')
    }
  }, [target, description])
  if (!tip) return null
  return (
    <div ref={root} className="home-coach" data-target={tip.target}>
      <div className="coach-bubble">
        <span id={description} role="status">
          {tip.message}
        </span>
        <button
          className="coach-next"
          aria-label={more ? '下一条提示' : '收起提示'}
          onClick={() => (more ? next(index + 1) : dismiss())}
        >
          {more ? <ArrowRight size={17} /> : <X size={16} />}
        </button>
      </div>
    </div>
  )
}
