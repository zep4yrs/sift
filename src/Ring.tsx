import { useEffect, useRef, useState, type CSSProperties } from 'react'
import { type Kind } from './api'
import { KindIcon, colors, kinds } from './ui'
import {
  Archive,
  AudioLines,
  BookOpen,
  Camera,
  Files,
  FolderKanban,
  GraduationCap,
  Layers3,
  Presentation,
  ReceiptText,
  Route,
  type LucideIcon,
} from 'lucide-react'
export type Spoke = {
  kind: Kind
  label: string
  count?: number
  title?: string
  path?: string
  sub?: string
  overview?: { total: string; recent: string; format: string; place: string }
}
function SubjectMark({ s }: { s: Spoke }) {
  if (!s.path) return <KindIcon kind={s.kind} size={26} />
  const options: [RegExp, LucideIcon][] = [
    [/课程|试卷|代数|数学|笔记|学习|讲义/, GraduationCap],
    [/压缩|安装|软件/, Archive],
    [/视频|演示|路演/, Presentation],
    [/论文|阅读|文献|电子书/, BookOpen],
    [/音乐|乐团|艺人|专辑/, AudioLines],
    [/照片|图像|图片|相册| 年 [01]\d 月/, Camera],
    [/行程|机票|车票|出行/, Route],
    [/合同|报告|发票|票据|财务/, ReceiptText],
    [/项目|计划|工程/, FolderKanban],
  ]
  const Icon =
    options.find(([re]) => re.test(s.label))?.[1] ?? (s.overview?.format.includes('种') ? Layers3 : Files)
  return <Icon size={26} color="var(--ink)" strokeWidth={1.75} />
}

type RingProps = {
  spokes: Spoke[]
  active?: Kind
  reduced: boolean
  paused?: boolean
  phase?: number
  motionKey?: string
  progress?: number
}
const radians = Math.PI / 180
// Four independently spaced bands rotate their colour accents around fixed category anchors.
// The curves are sampled once, then only length and opacity are animated.
const palette = [
  '#1046ff',
  '#00c663',
  '#b43cff',
  '#ff4237',
  '#ff8700',
  '#00c2af',
  '#ffcf00',
  '#333946',
  '#7133fc',
]
const spans = [
  [
    [0, 25, 0],
    [25, 28, 7],
    [28, 55, 0],
    [55, 59, 7],
    [59, 108, 0],
    [108, 122, 8],
    [122, 137, 0],
    [137, 159, 3],
    [159, 164, 7],
    [164, 221, 3],
    [221, 242, 2],
    [242, 256, 6],
    [256, 268, 3],
    [268, 314, 0],
    [314, 320, 7],
    [320, 360, 0],
  ],
  [
    [0, 18, 3],
    [18, 34, 6],
    [34, 77, 3],
    [77, 97, 2],
    [97, 119, 8],
    [119, 166, 0],
    [166, 180, 6],
    [180, 213, 3],
    [213, 240, 6],
    [240, 262, 4],
    [262, 276, 6],
    [276, 316, 4],
    [316, 350, 4],
    [350, 360, 3],
  ],
  [
    [0, 18, 2],
    [18, 34, 3],
    [34, 49, 7],
    [49, 68, 0],
    [68, 95, 6],
    [95, 122, 1],
    [122, 155, 3],
    [155, 188, 2],
    [188, 208, 1],
    [208, 226, 7],
    [226, 252, 2],
    [252, 275, 3],
    [275, 298, 3],
    [298, 314, 0],
    [314, 334, 3],
    [334, 353, 3],
    [353, 360, 2],
  ],
  [
    [0, 17, 7],
    [17, 39, 1],
    [39, 62, 2],
    [62, 79, 7],
    [79, 90, 7],
    [90, 115, 4],
    [115, 130, 5],
    [130, 166, 3],
    [166, 197, 7],
    [197, 217, 4],
    [217, 246, 2],
    [246, 268, 1],
    [268, 290, 7],
    [290, 318, 0],
    [318, 337, 0],
    [337, 349, 1],
    [349, 360, 7],
  ],
]
const gaps = [
  [6, 42, 54, 75, 99, 128, 148, 158, 188, 229, 251, 267, 296, 326, 340],
  [18, 44, 80, 104, 118, 144, 172, 220, 243, 262, 292, 329],
  [4, 21, 55, 70, 103, 128, 140, 158, 182, 213, 221, 249, 262, 312, 331],
  [9, 28, 43, 67, 81, 96, 107, 140, 164, 195, 216, 235, 261, 282, 308, 326, 354],
]
const anchors = [301, 270, 239, 59, 90, 121]
const wave = (n: number) => 0.5 - 0.5 * Math.cos(n * Math.PI * 2)
const seed = (i: number) => {
  const n = Math.sin(i * 2341.59 + 12.1) * 6251.14
  return n - Math.floor(n)
}
function build(spokes: Spoke[]) {
  const rows = [] as {
    sn: number
    cs: number
    base: number
    height: number
    width: number
    c: string
    fade: number
    d: number
    layer: number
    dot: boolean
  }[]
  const totals = spokes.map((s) => s.count ?? 1)
  const max = Math.max(...totals, 1)
  for (let band = 0; band < 4; band++) {
    const n = [184, 211, 235, 262][band]
    for (let k = 0; k < n; k++) {
      const d = (k / n) * 360 + band * 0.31
      const seg = spans[band].find((x) => d >= x[0] && d < x[1])!
      const idx = seg[2]
      const weight = idx < 6 ? Math.sqrt(totals[idx] / max) : 0.45
      const dist = Math.min(...gaps[band].map((g) => Math.abs(g - d)))
      if (dist < (band < 2 ? 0.58 : 0.98)) continue
      const curve = wave((d + band * 29) / [64, 54, 48, 45][band])
      const pulse = Math.pow(wave((d + band * 5) / [94, 75, 111, 96][band]), 2)
      const flourish =
        band === 3 && d > 287 && d < 340
          ? Math.pow(Math.max(0, Math.sin(((d - 287) / 53) * Math.PI)), 1.1)
          : band === 3 && d > 120 && d < 170
            ? Math.pow(Math.max(0, Math.sin(((d - 120) / 50) * Math.PI)), 1.25)
            : 0
      const height =
        ([19, 22, 19, 12][band] + curve * [4, 7, 10, 7][band] + pulse * [3, 6, 9, 10][band] + flourish * 24) *
        (idx === 7 ? 0.78 : 1) *
        (0.91 + 0.09 * weight)
      const base =
        [204, 249, 294, 338][band] +
        Math.sin((d * 4 + band * 16) * radians) * [1.2, 1.8, 3.5, 3.3][band] -
        (band === 3 ? flourish * 5 : 0)
      const width =
        ([3.05, 2.8, 2.35, 1.95][band] + curve * 0.95 + pulse * 0.8 + flourish * 1.8) *
        (0.88 + 0.18 * seed(k + band * 384)) *
        (idx === 7 ? 0.73 : 1)
      const fade = (dist < 2.2 ? 0.66 : 1) * (idx === 7 ? 0.75 : 1)
      rows.push({
        sn: Math.sin(d * radians),
        cs: Math.cos(d * radians),
        c: palette[idx],
        base,
        height,
        width,
        fade,
        d,
        layer: band,
        dot: false,
      })
      if (
        band === 3 &&
        ((d > 298 && d < 345) || (d > 193 && d < 240) || (d > 117 && d < 141) || (d > 16 && d < 44)) &&
        k % 2 === 0
      ) {
        rows.push({
          sn: Math.sin(d * radians),
          cs: Math.cos(d * radians),
          c: palette[idx],
          base: base + height + 12 + seed(k) * 6,
          height: 2.8,
          width: 1.15 + seed(k),
          fade: 0.9,
          d,
          layer: 4,
          dot: true,
        })
      }
    }
  }
  return rows
}
export function Ring({ spokes, reduced, paused, active, phase, motionKey, progress }: RingProps) {
  const el = useRef<HTMLCanvasElement>(null)
  const opts = useRef({ phase, active, paused, progress })
  opts.current = { phase, active, paused, progress }
  const burst = useRef(0)
  useEffect(() => {
    burst.current = performance.now()
  }, [motionKey, active])
  const intro = useRef(0)
  const repaint = useRef<() => void>(() => {})
  useEffect(() => {
    repaint.current()
  }, [progress, phase, active])
  const seedKey = spokes.map((s) => (s.count ?? 1) + s.kind).join('|')
  useEffect(() => {
    const canvas = el.current
    if (!canvas) return
    const ctx = canvas.getContext('2d', { alpha: true })
    if (!ctx) return
    const bars = build(spokes)
    let w = 0,
      dpr = 1,
      raf = 0,
      last = -1000
    const media = matchMedia('(prefers-reduced-motion: reduce)')
    if (!intro.current) intro.current = performance.now()
    const start = intro.current
    function resize() {
      if (!canvas) return
      w = canvas.clientWidth
      dpr = Math.min(2, window.devicePixelRatio || 1)
      canvas.width = Math.round(w * dpr)
      canvas.height = Math.round(w * dpr)
      last = -1e3
      render(performance.now())
    }
    function render(t: number) {
      if (!ctx || !canvas || !w || document.hidden) return
      const quiet = reduced || media.matches
      const { active, paused, phase, progress } = opts.current
      const activeIdx = active ? kinds.indexOf(active) : -1
      const time = quiet || paused ? 0 : t * 0.001
      const sweep = quiet || paused ? 1 : Math.min(1, (t - start) / 860)
      const event = (t - burst.current) / 1550
      const size = w * dpr,
        scale = size / 820
      ctx.setTransform(scale, 0, 0, scale, size / 2, size / 2)
      ctx.clearRect(-412, -412, 824, 824)
      ctx.lineCap = 'butt'
      const breathing = Math.sin(time * 1.03) * 0.5 + 0.5
      for (const b of bars) {
        const d = b.d,
          layer = b.layer
        const init =
          sweep === 1
            ? 1
            : Math.min(
                1,
                Math.max(0, (sweep * 0.98 + 0.02 - (((d + 72) % 360) / 360) * 0.42 - layer * 0.046) * 3.2),
              )
        const ease = 1 - Math.pow(1 - init, 3)
        const a = Math.sin(d * 0.069 - time * 1.38 + layer * 0.82)
        const q = Math.sin(d * 0.137 + time * 2.04 - layer * 0.55)
        const beat = Math.pow(0.5 + 0.5 * Math.sin(d * 0.05 - time * 1.18 - layer * 0.38), 5)
        const wave =
          quiet || event >= 1 || activeIdx < 0
            ? 0
            : Math.exp(-Math.pow((((d - anchors[activeIdx] + 540) % 360) - 180 - event * 145) / 15, 2)) *
              (1 - event)
        const grow = (a * 2.8 + q * 1.25 + beat * 8.6 + breathing * 1.4) * (layer >= 2 ? 1 : 0.72)
        const h = (b.height + grow + wave * 18) * (ease * 0.9 + 0.1)
        const r =
          b.base +
          Math.sin(time * 0.85 + layer * 0.66) * 2.1 +
          q * 1.5 +
          breathing * 2.4 +
          wave * 3 -
          (1 - ease) * 18
        const stepFade = phase == null ? 1 : 0.4 + 0.6 * Math.max(0.35, d < phase * 60 ? 1 : 0.28)
        ctx.globalAlpha = Math.min(1, b.fade * (0.91 + 0.09 * beat) * ease * stepFade)
        if (!b.dot) {
          ctx.strokeStyle = b.c
          ctx.lineWidth = b.width * (0.97 + beat * 0.1)
          ctx.beginPath()
          ctx.moveTo(b.sn * r, -b.cs * r)
          ctx.lineTo(b.sn * (r + h), -b.cs * (r + h))
          ctx.stroke()
        } else {
          ctx.fillStyle = b.c
          ctx.beginPath()
          ctx.arc(b.sn * (r + grow * 0.82), -b.cs * (r + grow * 0.82), b.width + 0.3, 0, Math.PI * 2)
          ctx.fill()
        }
      }
      ctx.globalAlpha = 1
      // The fixed inner rail shows a real fraction, independent of the
      // moving highlight. It stays meaningful with reduced motion enabled.
      if (progress != null) {
        ctx.lineCap = 'round'
        const angle = -Math.PI / 2 + Math.PI * 2 * progress
        ctx.lineWidth = 2.5
        ctx.strokeStyle = '#ebeff8'
        ctx.beginPath()
        ctx.arc(0, 0, 187, 0, 2 * Math.PI)
        ctx.stroke()
        ctx.lineWidth = 4.2
        ctx.strokeStyle = progress >= 1 ? '#04be72' : '#164cff'
        ctx.beginPath()
        ctx.arc(0, 0, 187, -Math.PI / 2, angle)
        ctx.stroke()
        ctx.fillStyle = ctx.strokeStyle
        ctx.beginPath()
        ctx.arc(187 * Math.cos(angle), 187 * Math.sin(angle), 4, 0, Math.PI * 2)
        ctx.fill()
      }
      if (!quiet && !paused) {
        const scanning = progress != null && progress < 1
        // A bounded set of particles, even for very large directories.
        const amount = scanning ? 42 : 18
        for (let j = 0; j < amount; j++) {
          const v = seed(j + 219)
          const travel = (v + time * (scanning ? 0.285 : 0.073)) % 1
          const d = travel * 2 * Math.PI + seed(j + 15) * 3.1
          const r = scanning ? 199 + (1 - travel) * 168 : 365 + 21 * v + 8 * Math.sin(time * 1.4 + j)
          const alpha = Math.sin(travel * Math.PI) ** 2
          ctx.globalAlpha = alpha * (scanning ? 0.9 : 0.65)
          ctx.fillStyle = palette[j % 6]
          ctx.beginPath()
          ctx.arc(Math.cos(d) * r, Math.sin(d) * r, 1.15 + 1.6 * v, 0, 2 * Math.PI)
          ctx.fill()
        }
        if (activeIdx >= 0 && event >= 0 && event < 1) {
          const center = anchors[activeIdx] * radians - Math.PI / 2
          for (let j = 0; j < 32; j++) {
            const t = Math.min(1, Math.max(0, (event - seed(j + 70) * 0.34) * 1.55))
            const angle = center + (seed(j + 120) - 0.5) * 0.94 * (1 - t) + Math.sin(t * Math.PI) * 0.21
            const radius = 213 + t * 163 + seed(j + 621) * 9
            ctx.globalAlpha = Math.sin(t * Math.PI) * 0.8
            ctx.fillStyle = palette[activeIdx]
            ctx.beginPath()
            ctx.arc(
              Math.cos(angle) * radius,
              Math.sin(angle) * radius,
              1.6 + seed(j + 27) * 1.5,
              0,
              2 * Math.PI,
            )
            ctx.fill()
          }
        }
        ctx.globalAlpha = 1
      }
    }
    function draw(t: number) {
      if (document.hidden) return
      const quiet = reduced || media.matches || opts.current.paused
      if (t - last > (t - start < 1100 || t - burst.current < 1650 ? 15 : quiet ? 300 : 42)) {
        render(t)
        last = t
      }
      if (!quiet || t - start < 1150) raf = requestAnimationFrame(draw)
    }
    function resume() {
      cancelAnimationFrame(raf)
      if (!document.hidden) {
        last = -1000
        raf = requestAnimationFrame(draw)
      }
    }
    repaint.current = () => {
      if (reduced || media.matches || opts.current.paused) render(performance.now())
    }
    const ro = new ResizeObserver(resize)
    ro.observe(canvas)
    document.addEventListener('visibilitychange', resume)
    media.addEventListener('change', resume)
    resize()
    resume()
    return () => {
      cancelAnimationFrame(raf)
      repaint.current = () => {}
      ro.disconnect()
      document.removeEventListener('visibilitychange', resume)
      media.removeEventListener('change', resume)
    }
  }, [seedKey, reduced, paused])
  return <canvas className="ring-canvas" ref={el} aria-hidden="true" />
}
export function Orbit({
  spokes,
  open,
  reduced,
  paused,
  active,
  children,
  progress,
  motionKey,
}: {
  spokes: Spoke[]
  open: (s: Spoke) => void
  reduced: boolean
  paused: boolean
  active?: Kind
  children: React.ReactNode
  motionKey?: string
  progress?: number
}) {
  const [hover, setHover] = useState<Kind | null>(null)
  const [settled, settle] = useState<Kind | null>(null)
  const [keyboard, setKeyboard] = useState<Kind | null>(null)
  // Pointer movement only affects the nearby label, never canvas colours or the central controls.
  useEffect(() => {
    if (hover === null) return
    const timer = window.setTimeout(() => settle(hover), 260)
    return () => {
      clearTimeout(timer)
      settle(null)
    }
  }, [hover])
  const target = keyboard ?? (settled === hover ? settled : null)
  const focused = spokes.find((s) => s.kind === target && s.label)
  const current = focused?.overview
  function at(e: React.MouseEvent<HTMLDivElement>) {
    if (e.target !== e.currentTarget || progress != null) return null
    const bounds = e.currentTarget.getBoundingClientRect()
    const dx = ((e.clientX - bounds.left - bounds.width / 2) * 820) / bounds.width
    const dy = ((e.clientY - bounds.top - bounds.height / 2) * 820) / bounds.height
    const radius = Math.hypot(dx, dy)
    if (radius < 197 || radius > 384) return null
    const band = radius < 239 ? 0 : radius < 285 ? 1 : radius < 330 ? 2 : 3
    const d = (Math.atan2(dx, -dy) / radians + 360) % 360
    const k = spans[band].find(([a, b]) => d >= a && d < b)?.[2]
    if (k == null || k > 5) return null
    const hit = spokes[k]
    return hit?.label && hit.overview ? hit : null
  }
  const inspect = progress == null && !!current
  return (
    <div
      className={'orbit' + (inspect ? ' inspecting' : '')}
      onMouseMove={(e) => {
        if (e.target === e.currentTarget) setHover(at(e)?.kind ?? null)
        else if (!(e.target as Element).closest('.spoke')) setHover(null)
      }}
      onMouseLeave={() => setHover(null)}
      onClick={(e) => {
        const spoke = at(e)
        if (spoke) open(spoke)
      }}
    >
      <Ring
        spokes={spokes}
        reduced={reduced}
        paused={paused}
        active={active}
        motionKey={motionKey}
        progress={progress}
      />
      {spokes.map(
        (s, i) =>
          s.label && (
            <button
              key={s.kind}
              className={'spoke pos-' + i + (target === s.kind ? ' highlighted' : '')}
              style={{ '--ink': colors[s.kind] } as CSSProperties}
              aria-label={s.title ?? s.label + (s.count != null ? ' ' + s.count : '')}
              title={s.overview ? undefined : s.title}
              onClick={() => open(s)}
              onMouseEnter={() => setHover(s.kind)}
              onMouseLeave={() => setHover(null)}
              onFocus={(e) => {
                if (e.currentTarget.matches(':focus-visible')) setKeyboard(s.kind)
              }}
              onBlur={() => setKeyboard(null)}
            >
              <SubjectMark s={s} />
              <span>{s.label}</span>
              {s.sub && <small>{s.sub}</small>}
              {s.count != null && <b>{s.count.toLocaleString()}</b>}
              <i />
              {inspect && current && focused === s && (
                <span className="orbit-preview" aria-hidden="true">
                  <span>
                    {current.total} · {current.format}
                  </span>
                  <span>{current.recent}</span>
                  <span>{current.place}</span>
                </span>
              )}
            </button>
          ),
      )}
      <section className="hub">{children}</section>
    </div>
  )
}
