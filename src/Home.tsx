import { HomeCoach } from './HomeCoach'
import { HomeReceipt } from './HomeReceipt'
import { homeActivity } from './homeStatus'
import { collections, reviewSummary } from './library'
import { Steps } from './Batch'
import { useEffect, useMemo, useState } from 'react'
import {
  call,
  basename,
  dirname,
  readable,
  bytes,
  errText,
  type AutoActionId,
  type GuideActionId,
  type Entry,
  type Kind,
} from './api'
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
import { ArrowDownToLine, FlaskConical, LogOut } from 'lucide-react'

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
  const [view, setTheme] = useState<'type' | 'topic' | null>(null)
  const [example, setExample] = useState(0)
  const [bounds, setBounds] = useState(false)
  const [allGroups, showGroups] = useState(false)
  const [match, matchGroups] = useState('')
  const [groupPage, setGroupPage] = useState(0)
  const [hiddenTips, hideTip] = useState<Set<string>>(() => new Set())
  const guide = s.guide
  const activity = homeActivity(s)
  const showGuide =
    !guide.dismissed && (activity === 'guide' || activity === 'recovery' || activity === 'example')
  const showTip = showGuide && !hiddenTips.has(guide.step) && !bounds
  const done = useMemo(() => s.entries.filter((e) => e.status === 'moved'), [s.entries])
  const latest = done[0]
  const auto = s.autoSort
  const notice = s.notices.filter((n) => n !== auto?.halt?.reason).at(-1)
  const pending = useMemo(() => reviewSummary(s.inbox), [s.inbox])
  const waiting = s.inbox.find((i) => i.state === 'waiting')
  const activeWait = auto?.items.some((i) => ['writing', 'waiting', 'checking'].includes(i.stage))
  useEffect(() => {
    if (!s.active || !activeWait) return
    // Ask the kernel for fresh state instead of inferring completion from a local countdown.
    const t = setInterval(() => void refresh(), 1000)
    return () => clearInterval(t)
  }, [s.active, activeWait, refresh])
  useEffect(() => {
    if (
      s.active ||
      showTip ||
      s.config.reduceMotion ||
      matchMedia('(prefers-reduced-motion: reduce)').matches
    )
      return
    const t = setInterval(() => {
      if (!document.hidden) setExample((old) => (old + 1) % examples.length)
    }, 6200)
    return () => clearInterval(t)
  }, [s.active, showTip, s.config.reduceMotion])
  const [exampleKind, from, to, path] = examples[example]
  const groups = useMemo(() => collections(done), [done])
  const shownGroups = useMemo(() => {
    const q = match.trim().toLowerCase()
    if (!q || !allGroups) return groups
    return groups.filter(
      (g) =>
        [g.name, ...g.folders.map((f) => readable(f, s)), readable(g.source, s)]
          .join(' ')
          .toLowerCase()
          .includes(q) ||
        g.entries.some((e) =>
          [basename(e.destination), basename(e.source), e.heading].join(' ').toLowerCase().includes(q),
        ),
    )
  }, [groups, match, s, allGroups])
  const currentGroupPage = Math.max(0, Math.min(groupPage, Math.ceil(shownGroups.length / 24) - 1))
  const theme = view ?? (groups.length >= 3 ? 'topic' : 'type')
  const activeCollection = groups.findIndex((group) => group.entries.some((e) => e.id === latest?.id))
  const summary = (rows: Entry[]) => {
    if (!rows.length) return undefined
    const locations = new Set(rows.map((e) => dirname(e.destination)))
    const formats = [
      ...new Set(
        rows.map((e) =>
          e.directory ? '目录' : basename(e.destination).split('.').at(-1)?.toUpperCase() || '文件',
        ),
      ),
    ]
    return {
      total: bytes(rows.reduce((n, i) => n + i.size, 0)),
      recent: basename(rows[0].destination),
      place:
        locations.size === 1 ? readable(dirname(rows[0].destination), s) : locations.size + ' 个归档位置',
      format: formats.length === 1 ? formats[0] : formats.length + ' 种格式',
    }
  }
  const spokes = useMemo(
    () =>
      kinds.map((kind, i): Spoke => {
        if (!s.active) return { kind, label: labels[kind], title: '设置' + labels[kind] + '的去向' }
        if (theme === 'topic' && groups.length) {
          const g = groups[i]
          if (i === 5 && groups.length > 6)
            return {
              kind,
              label: '更多分组',
              count: groups.slice(5).reduce((a, g) => a + g.entries.length, 0),
            }
          if (g) {
            const display = g.name.split(' / ')[0].replace(/期末模拟试卷$/, '') || g.name
            const detail = g.folders.length > 1 ? g.folders.length + ' 个位置' : readable(g.folders[0], s)
            const overview = summary(g.entries)
            const sub = g.folders.length > 1 ? detail : overview?.format
            return {
              kind,
              label: display,
              count: g.entries.length,
              title: g.name + ' · ' + detail,
              path: g.id,
              sub,
              overview,
            }
          }
          return { kind, label: '', count: 0 }
        }
        const rows = done.filter((e) => e.kind === kind)
        return { kind, label: labels[kind], count: rows.length, overview: summary(rows) }
      }),
    [done, groups, theme, s.active, s.places],
  )
  const pick = (spoke: Spoke) => {
    if (!s.active) {
      setup(0)
      return
    }
    if (theme === 'topic' && groups.length) {
      if (spoke.path) history('group:' + spoke.path)
      else {
        matchGroups('')
        setGroupPage(0)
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
  const lastBatch = latest ? done.filter((e) => e.batch === latest.batch) : []
  const locate = (e: Entry) => task('', () => call('locate', { id: e.id, history: true }))
  const changePause = (next: boolean) =>
    task('', async () => {
      try {
        await call('pause', { paused: next })
        await refresh()
        if (!next) notify('已恢复自动整理')
      } catch (e) {
        await refresh().catch(() => {})
        notify(errText(e))
      }
    })
  const interrupted = auto?.halt?.kind === 'interrupted'
  const pause = () => changePause(!s.paused)
  const act = (id: AutoActionId) => {
    if (id === 'preview_old') review()
    else if (id === 'view_scope') go('prefs')
    else if (id === 'adjust_scope') setup(1)
    else if (id === 'open_pending' || id === 'progress') go('pending')
    else if (id === 'resume') {
      if (s.paused || auto?.halt) changePause(false)
    } else if (id === 'check_sources') go('prefs', 'paths')
    else if (id === 'locate') {
      const entry = auto?.last
      if (entry) task('', () => call('locate', { id: entry.entryId, history: true }))
    } else if (id === 'undo') {
      if (auto?.last) undo([auto.last.entryId])
    } else if (id === 'conflicts') history('conflict')
  }
  const trySample = () =>
    task('投递样本', async () => {
      await call('inject')
      await refresh()
    })
  const download = s.lab && s.sampleReady && activity === 'guide' && guide.step === 'lab_download'
  const showPreview =
    !s.lab &&
    !latest &&
    !pending.files &&
    ((activity === 'guide' && ['preview_old', 'empty_inbox'].includes(guide.step)) ||
      (activity === 'automatic' && (auto?.focus.kind === 'idle' || auto?.focus.kind === 'legacy')))
  const previewButton = (
    <button
      className={showPreview ? 'receipt preview-existing' : 'subtle preview-existing'}
      data-tip="existing"
      onClick={() => review()}
      aria-label="预览已有文件"
    >
      <ScanText size={18} />
      预览已有文件
      {!!auto?.legacyFiles && <span className="legacy-count">{auto.legacyFiles}</span>}
      {showPreview && <ArrowUpRight size={16} />}
    </button>
  )
  const skipGuide = () =>
    task(
      '',
      async () => {
        await call('guide', { action: 'skip' })
        await refresh()
      },
      () => notify('已跳过新手引导，可在设置中重新打开'),
    )
  const guideAct = (id: GuideActionId) => {
    if (id === 'open_preview') review()
    else if (id === 'try_lab') enter()
    else if (id === 'inject') void trySample()
    else if (id === 'locate') {
      if (!guide.entryId) return
      void task('', async () => {
        await call('guide', { action: 'locate' })
        await call('locate', { id: guide.entryId, history: true })
        await refresh()
      })
    } else if (id === 'search_old') {
      void task('', async () => {
        await call('guide', { action: 'search_old' })
        await refresh()
        go('search', guide.oldName)
      })
    } else if (id === 'undo') {
      if (guide.entryId) undo([guide.entryId])
    } else if (id === 'review_conflict') {
      history('conflict')
    } else if (id === 'finish_guide') {
      void task(
        '',
        async () => {
          await call('guide', { action: 'complete' })
          await refresh()
        },
        () => notify('已完成新手引导'),
      )
    }
  }
  const skip = showGuide && guide.step !== 'restored' && (
    <button className="subtle guide-skip" onClick={skipGuide}>
      跳过引导
    </button>
  )
  const mode =
    auto?.caption ??
    (s.paused ? '已暂停' : s.config.mode === 'preview' ? '仅预览' : s.waiting ? '正在观察' : '自动整理中')
  const progress = s.indexing
  const indexing = progress.phase !== 'idle'
  const progressPct = progress.total ? Math.round((100 * progress.processed) / progress.total) : 0
  const openIndex = async () => {
    if (progress.phase === 'finished') {
      await task('', async () => {
        await call('index_control', { action: 'dismiss' })
        await refresh()
      })
    }
    review()
  }
  return (
    <main
      className={'home ' + (s.active ? 'live' : 'welcome')}
      data-guide-step={showGuide ? guide.step : undefined}
    >
      <div className="home-stage">
        <Orbit
          spokes={spokes}
          open={pick}
          reduced={s.config.reduceMotion}
          paused={s.paused}
          active={
            !s.active
              ? exampleKind
              : theme === 'topic' && groups.length
                ? kinds[Math.min(5, Math.max(activeCollection, 0))]
                : (waiting?.kind ?? latest?.kind)
          }
          progress={indexing ? progressPct / 100 : undefined}
          motionKey={!s.active ? String(example) : latest?.id}
        >
          {!s.active ? (
            <div className="welcome-hub">
              <h1>让文件归位</h1>
              <button data-tip="setup" className="primary start" onClick={() => setup()}>
                {s.draft ? '继续设置' : '开始设置'}
                <ArrowRight size={18} />
              </button>
              <button data-tip="sample" className="textlink try" onClick={enter}>
                <FlaskConical size={15} />
                用样本体验
              </button>
            </div>
          ) : (
            <div className="live-hub">
              <button
                className={'live-caption ' + (s.paused ? 'resting' : '')}
                data-tip="watch"
                onClick={interrupted ? () => history('conflict') : pause}
                title={interrupted ? '核对记录' : s.paused ? '点击恢复' : '点击暂停'}
              >
                <i className="led" />
                {mode}
                {interrupted ? (
                  <ArrowUpRight size={12} />
                ) : s.paused ? (
                  <Play size={12} />
                ) : (
                  <Pause className="hover-only" size={12} />
                )}
              </button>
              <button
                className={'total' + (indexing ? ' index-pct' : '')}
                onClick={indexing ? openIndex : () => history()}
                aria-label={indexing ? '查看识别进度' : '已归档 ' + done.length + ' 项，查看历史'}
              >
                <Counter value={indexing ? progressPct : done.length} reduced={s.config.reduceMotion} />
                <span>
                  {indexing
                    ? progress.phase === 'finished'
                      ? '识别完成'
                      : progress.phase === 'paused'
                        ? '识别暂停'
                        : '正在识别'
                    : '已归档'}
                </span>
              </button>
              {pending.files ? (
                <button onClick={() => go('pending')} className="attention">
                  <span className="orange-dot" />
                  {pending.files} 待核对
                  {pending.decisions < pending.files ? <small>{pending.decisions} 次决定</small> : null}
                  <ArrowUpRight size={17} />
                </button>
              ) : showPreview ? (
                <button className="attention" onClick={enter}>
                  <FlaskConical size={16} />
                  用样本体验
                </button>
              ) : null}
            </div>
          )}
        </Orbit>
      </div>
      <div className="activity-zone">
        {activity === 'example' ? (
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
        ) : download ? (
          <button className="receipt preview-existing" data-tip="download" onClick={trySample}>
            <ArrowDownToLine size={18} />
            模拟下载 D 卷
          </button>
        ) : showPreview ? (
          previewButton
        ) : activity === 'index' ? (
          <button className={'receipt index-status ' + progress.phase} onClick={openIndex}>
            <div className="receipt-name">
              <ScanText size={21} />
              <strong>
                {progress.phase === 'finished'
                  ? '识别完成'
                  : progress.phase === 'paused'
                    ? '识别已暂停'
                    : '正在本机识别标题'}
              </strong>
              <span>
                {progress.processed} / {progress.total}
              </span>
              <ArrowUpRight size={15} />
            </div>
            <div className="index-track">
              <i style={{ width: progressPct + '%' }} />
            </div>
            <div className="receipt-path">
              {progress.phase === 'finished'
                ? '查看分组和命名建议'
                : progress.phase === 'paused'
                  ? '查看识别任务'
                  : '存量文件保持原位'}
            </div>
          </button>
        ) : (
          <HomeReceipt s={s} latest={latest} owner={activity} act={act} teach={guideAct} locate={locate} />
        )}
      </div>
      <footer className="home-foot">
        {!s.active ? (
          <>
            <span className="quiet">
              <ShieldCheck size={18} />
              仅在本机处理
            </span>
            <div className="foot-actions">
              {skip}
              <button className="subtle" onClick={() => setBounds(true)}>
                哪些文件不会动 <ArrowUpRight size={15} />
              </button>
            </div>
          </>
        ) : (
          <>
            <div className="foot-actions">
              {s.protectedDirs > 0 && (
                <button className="subtle" onClick={() => review('folders')}>
                  <ShieldCheck size={18} />
                  {s.protectedDirs} 个文件夹保持原位
                </button>
              )}
            </div>
            <div className="foot-actions">
              {skip}
              {!showPreview && previewButton}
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
          {s.sampleReady && !download && (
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
      {notice && (
        <button
          className="notice-bar"
          onClick={() => (s.entries.some((e) => e.status === 'conflict') ? history('conflict') : go('prefs'))}
        >
          {notice}
          <ArrowUpRight size={15} />
        </button>
      )}
      {allGroups && (
        <Overlay title="所有资料组" close={() => showGroups(false)}>
          <label className="field">
            <input
              type="search"
              placeholder="查找组名、文件夹或文件名"
              value={match}
              onChange={(e) => {
                matchGroups(e.target.value)
                setGroupPage(0)
              }}
            />
          </label>
          <div className="batch-tools">
            <span>{shownGroups.length} 组</span>
            <Steps page={currentGroupPage} size={24} total={shownGroups.length} move={setGroupPage} />
          </div>
          <div className="all-groups" key={currentGroupPage + ':' + match}>
            {!shownGroups.length && <p className="dialog-copy">没有匹配的资料组，试试原文件名。</p>}
            {shownGroups.slice(currentGroupPage * 24, (currentGroupPage + 1) * 24).map((g) => (
              <button key={g.id} onClick={() => history('group:' + g.id)}>
                <KindIcon kind={g.entries[0].kind} folder size={20} />
                <span className="info-lines">
                  <strong>{g.name}</strong>
                  <small>
                    {readable(g.source, s)} →{' '}
                    {g.folders.length > 1 ? g.folders.length + ' 个位置' : readable(g.folders[0], s)}
                  </small>
                </span>
                <b>{g.entries.length}</b>
                <ArrowUpRight size={16} />
              </button>
            ))}
          </div>
        </Overlay>
      )}
      {showTip && (
        <HomeCoach key={guide.step} s={s} dismiss={() => hideTip((old) => new Set(old).add(guide.step))} />
      )}
      {bounds && (
        <Overlay title="这些文件会留在原位" close={() => setBounds(false)}>
          <dl className="details">
            <dt>文件夹</dt>
            <dd>默认只看所选位置的第一层。工程和软件不拆开，普通文件夹要经过单独预检与确认才可整体移动。</dd>
            <dt>旧文件</dt>
            <dd>首次启用不会搬走以前的文件。可用「预览已有文件」核对后再整理。</dd>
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
