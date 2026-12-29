import { useEffect, useMemo, useState } from 'react'
import { call, basename, dirname, readable, type Entry, type Kind } from './api'
import { Orbit, type Spoke } from './Ring'
import {
  kinds,
  labels,
  KindIcon,
  ArrowUpRight,
  ArrowRight,
  Pause,
  Play,
  ShieldCheck,
  Undo2,
  ScanText,
  Overlay,
  type AppProps,
} from './ui'
import { ArrowDownToLine, Clock3, FlaskConical, LogOut, PackageOpen } from 'lucide-react'

type Props = AppProps & {
  history: (filter?: Kind | string) => void
  review: (scope?: Kind | 'folders') => void
  undo: (ids: string[]) => void
  setup: (step?: number) => void
  enter: () => void
  leave: () => void
}
const examples = [
  ['document', '004.pdf', '线性代数期末模拟试卷_D卷.pdf', '文档 / 学习 / 线性代数'],
  ['image', '截图_2026-11-04.png', '项目评审流程图.png', '文档 / 项目资料'],
  ['document', 'download(2).pdf', '十一月差旅报销单.pdf', '文档 / 财务票据'],
] as const
function Counter({ value, reduced }: { value: number; reduced: boolean }) {
  const [current, setCurrent] = useState(value)
  useEffect(() => {
    if (reduced || matchMedia('(prefers-reduced-motion: reduce)').matches || value === current) {
      setCurrent(value)
      return
    }
    let raf = 0
    const start = performance.now()
    const delta = value - current
    const frame = (t: number) => {
      const pct = Math.min(1, (t - start) / 480)
      setCurrent(Math.round(value - delta * Math.pow(1 - pct, 3)))
      if (pct < 1) raf = requestAnimationFrame(frame)
    }
    raf = requestAnimationFrame(frame)
    return () => cancelAnimationFrame(raf)
  }, [value, reduced])
  return (
    <span className={'big-number ' + (current >= 10000 ? 'compact' : '')}>{current.toLocaleString()}</span>
  )
}
export function Home({ s, go, task, refresh, history, review, undo, setup, enter, leave, notify }: Props) {
  const [theme, setTheme] = useState<'type' | 'topic'>('type')
  const [example, setExample] = useState(0)
  const [bounds, setBounds] = useState(false)
  const [allGroups, showGroups] = useState(false)
  const [match, matchGroups] = useState('')
  const done = useMemo(() => s.entries.filter((e) => e.status === 'moved'), [s.entries])
  const latest = done[0]
  const pending = s.inbox.filter((i) => i.state !== 'waiting')
  const waiting = s.inbox.find((i) => i.state === 'waiting')
  const [now, setNow] = useState(Date.now())
  useEffect(() => {
    if (!waiting) return
    const t = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(t)
  }, [waiting])
  const updated = useMemo(() => Date.now(), [s.revision, waiting?.name])
  const lastBatch = latest ? done.filter((e) => e.batch === latest.batch) : []
  useEffect(() => {
    if (s.active || s.config.reduceMotion || matchMedia('(prefers-reduced-motion: reduce)').matches) return
    const t = setInterval(() => {
      if (!document.hidden) setExample((old) => (old + 1) % examples.length)
    }, 6200)
    return () => clearInterval(t)
  }, [s.active, s.config.reduceMotion])
  const [exampleKind, from, to, path] = examples[example]
  const groups = useMemo(() => {
    const map = new Map<string, Entry[]>()
    for (const entry of done) {
      const key = dirname(entry.destination)
      if (!map.has(key)) map.set(key, [])
      map.get(key)!.push(entry)
    }
    return [...map].sort((a, b) => b[1].length - a[1].length)
  }, [done])
  const spokes = useMemo(
    () =>
      kinds.map((kind, i): Spoke => {
        if (!s.active) return { kind, label: labels[kind], title: '设置' + labels[kind] + '的去向' }
        if (theme === 'topic' && groups.length) {
          const g = groups[i]
          if (i === 5 && groups.length > 6)
            return { kind, label: '更多分组', count: groups.slice(5).reduce((a, g) => a + g[1].length, 0) }
          if (g) {
            const label = basename(g[0])
            const display = ['来自下载', '已归档', '收件箱'].includes(label)
              ? basename(dirname(g[0])) || label
              : ['试卷与答案', '期末模拟试卷'].includes(label)
                ? basename(dirname(g[0]))
                : label
            return { kind, label: display, count: g[1].length, title: readable(g[0], s), path: g[0] }
          }
          return { kind, label: '', count: 0 }
        }
        return { kind, label: labels[kind], count: done.filter((e) => e.kind === kind).length }
      }),
    [done, groups, theme, s],
  )
  const pick = (spoke: Spoke) => {
    if (!s.active) {
      setup(0)
      return
    }
    if (theme === 'topic' && groups.length) {
      if (spoke.path) history('dir:' + spoke.path)
      else {
        matchGroups('')
        showGroups(true)
      }
      return
    }
    if (spoke.count) {
      history(spoke.kind)
      return
    }
    review(spoke.kind)
  }
  const locate = (e: Entry) => task('', () => call('locate', { id: e.id, history: true }))
  const pause = () =>
    task('', async () => {
      await call('pause', { paused: !s.paused })
      await refresh()
      notify(s.paused ? '已恢复自动整理' : '自动整理已暂停')
    })
  const trySample = () =>
    task('投递样本', async () => {
      await call('inject')
      await refresh()
      notify('已模拟下载 004.pdf，保留 10 秒后再归档')
    })
  const mode = s.paused
    ? '已暂停'
    : s.config.mode === 'preview'
      ? '仅预览'
      : s.waiting
        ? '正在观察'
        : '自动整理中'
  const remaining = Math.max(0, (waiting?.remaining ?? 0) - Math.floor((now - updated) / 1000))
  const latestName = latest ? basename(latest.source) : ''
  const latestTarget = latest ? basename(latest.destination) : ''
  return (
    <main className={'home ' + (s.active ? 'live' : 'welcome')}>
      <div className="home-stage">
        <Orbit
          spokes={spokes}
          open={pick}
          reduced={s.config.reduceMotion}
          paused={s.paused}
          active={!s.active ? exampleKind : (waiting?.kind ?? latest?.kind)}
          motionKey={!s.active ? String(example) : latest?.id}
        >
          {!s.active ? (
            <div className="welcome-hub">
              <div className="live-caption">
                <i className="led" />
                本机就绪
              </div>
              <h1>让文件归位</h1>
              <p>识别内容，自动命名与归组</p>
              <button className="primary start" onClick={() => setup()}>
                {s.draft ? '继续设置' : '开始设置'}
                <ArrowRight size={18} />
              </button>
              <button className="textlink try" onClick={enter}>
                <FlaskConical size={15} />
                用样本体验
              </button>
            </div>
          ) : (
            <div className="live-hub">
              <button
                className={'live-caption ' + (s.paused ? 'resting' : '')}
                onClick={pause}
                title={s.paused ? '点击恢复' : '点击暂停'}
              >
                <i className="led" />
                {mode}
                {s.paused ? <Play size={12} /> : <Pause className="hover-only" size={12} />}
              </button>
              <button
                className="total"
                onClick={() => history()}
                aria-label={'已归档 ' + done.length + ' 项，查看历史'}
              >
                <Counter value={done.length} reduced={s.config.reduceMotion} />
                <span>已归档</span>
              </button>
              {pending.length ? (
                <button onClick={() => go('pending')} className="attention">
                  <span className="orange-dot" />
                  {pending.length} 待核对
                  <ArrowUpRight size={17} />
                </button>
              ) : (
                <button className="attention" onClick={() => review()}>
                  <ScanText size={17} />
                  查看存量 <ArrowUpRight size={16} />
                </button>
              )}
            </div>
          )}
        </Orbit>
      </div>
      <div className="activity-zone">
        {!s.active ? (
          <div key={example} className="receipt sample-example">
            <div className="receipt-name">
              <KindIcon kind={exampleKind} />
              <span>{from}</span>
              <ArrowRight size={17} />
              <strong>{to}</strong>
            </div>
            <div className="receipt-path">
              <small>示例</small>
              {path}
            </div>
          </div>
        ) : waiting ? (
          <button className="receipt" onClick={() => go('pending')}>
            <div className="receipt-name">
              <Clock3 size={22} color="#ef8500" />
              <strong>{waiting.name}</strong>
              <span>仍在原位</span>
            </div>
            <div className="receipt-path">
              {s.paused
                ? '暂停中，恢复后再核对'
                : remaining > 0
                  ? '约 ' + remaining + ' 秒后复查'
                  : '等待写入完成'}
              {s.waiting > 1 ? ' · 另有 ' + (s.waiting - 1) + ' 项' : ''}
            </div>
          </button>
        ) : latest ? (
          <button
            className="receipt"
            key={latest.id}
            onClick={() => locate(latest)}
            title={'在资源管理器中定位 ' + latest.destination}
          >
            <div className="receipt-name">
              <KindIcon kind={latest.kind} folder={latest.directory} />
              <span>{latestName}</span>
              {latestTarget !== latestName && (
                <>
                  <ArrowRight size={16} />
                  <strong>{latestTarget}</strong>
                </>
              )}
              {lastBatch.length > 1 && <em>等 {lastBatch.length} 项</em>}
            </div>
            <div className="receipt-path">
              <span>{readable(dirname(latest.destination), s)}</span>
              <ArrowUpRight size={15} />
            </div>
          </button>
        ) : (
          <button className="receipt" onClick={() => review()}>
            <div className="receipt-name">
              <PackageOpen size={22} color="#164cff" />
              <strong>{s.oldFiles ? '预览现有的 ' + s.oldFiles + ' 份文件' : '已准备好接收新文件'}</strong>
              <ArrowUpRight size={16} />
            </div>
            <div className="receipt-path">
              {s.oldFiles
                ? '先看去向，确认后再归档'
                : s.config.sources.map((p) => readable(p, s)).join(' · ')}
            </div>
          </button>
        )}
      </div>
      <footer className="home-foot">
        {!s.active ? (
          <>
            <span className="quiet">
              <ShieldCheck size={18} />
              本机处理 · 首次试跑只读
            </span>
            <button className="subtle" onClick={() => setBounds(true)}>
              哪些文件不会动
              <ArrowUpRight size={15} />
            </button>
          </>
        ) : (
          <>
            <button className="subtle" onClick={() => review('folders')}>
              <ShieldCheck size={20} />
              {s.protectedDirs} 个文件夹保持原位
            </button>
            <div className="foot-actions">
              <button className="subtle" onClick={() => review()} title="扫描来源中的已有文件">
                <ScanText size={18} />
                存量预览
              </button>
              {latest && (
                <button className="subtle" onClick={() => undo(lastBatch.map((i) => i.id))}>
                  <Undo2 size={18} />
                  撤销上次归档
                </button>
              )}
            </div>
          </>
        )}
      </footer>
      {s.active && (
        <div className="view-toggle" aria-label="圆环查看方式">
          <button className={theme === 'type' ? 'chosen' : ''} onClick={() => setTheme('type')}>
            文件类型
          </button>
          <i />
          <button
            className={theme === 'topic' ? 'chosen' : ''}
            disabled={!groups.length}
            onClick={() => setTheme('topic')}
          >
            资料分组
          </button>
        </div>
      )}
      {s.lab && (
        <div className="lab-tools">
          {s.sampleReady && (
            <button className="plain" onClick={trySample}>
              <ArrowDownToLine size={16} />
              模拟下载 D 卷
            </button>
          )}
          <button className="plain" onClick={leave}>
            退出体验
            <LogOut size={15} />
          </button>
        </div>
      )}
      {s.notices.length > 0 && (
        <button className="notice-bar" onClick={() => go('prefs')}>
          {s.notices.at(-1)}
          <ArrowUpRight size={15} />
        </button>
      )}
      {allGroups && (
        <Overlay title="所有资料组" close={() => showGroups(false)}>
          <label className="field">
            <input
              type="search"
              placeholder="查找分组或文件夹"
              value={match}
              onChange={(e) => matchGroups(e.target.value)}
            />
          </label>
          <div className="all-groups">
            {groups
              .filter(([dir]) => readable(dir, s).toLowerCase().includes(match.trim().toLowerCase()))
              .map(([dir, rows]) => (
                <button key={dir} onClick={() => history('dir:' + dir)}>
                  <KindIcon kind={rows[0].kind} folder size={20} />
                  <span className="info-lines">
                    <strong>{basename(dir)}</strong>
                    <small>{readable(dir, s)}</small>
                  </span>
                  <b>{rows.length}</b>
                  <ArrowUpRight size={16} />
                </button>
              ))}
          </div>
        </Overlay>
      )}
      {bounds && (
        <Overlay title="这些文件会留在原位" close={() => setBounds(false)}>
          <dl className="details">
            <dt>文件夹</dt>
            <dd>默认只看所选位置的第一层。工程和软件不拆开，普通文件夹要经过单独预检与确认才可整体移动。</dd>
            <dt>旧文件</dt>
            <dd>首次启用不会搬走以前的文件。可以在存量预览里核对后再整理。</dd>
            <dt>新下载</dt>
            <dd>完成下载后会留出使用时间。遇到占用、同名、跨盘或不明确的归属时，保留原位。</dd>
            <dt>回收站</dt>
            <dd>由 Windows 管理，拾序不会替你清空。</dd>
          </dl>
          <div className="actions">
            <button className="primary" onClick={() => setBounds(false)}>
              明白了
            </button>
          </div>
        </Overlay>
      )}
    </main>
  )
}
