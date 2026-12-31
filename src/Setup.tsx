import { useState, useEffect, useMemo, useRef } from 'react'
import {
  ArrowDownToLine,
  ScanText,
  Music2,
  ChevronLeft,
  Search,
  Monitor,
  ChevronRight,
  Plus,
  FolderPlus,
  Eye,
  LockKeyhole,
  PencilLine,
  ShieldCheck,
  Trash2,
  FolderSearch,
  History,
  Database,
  FolderOutput,
} from 'lucide-react'
import {
  call,
  basename,
  join,
  readable,
  modeNames,
  type Config,
  type Mode,
  type Route,
  type Topic,
  type Scan,
  type Snapshot,
} from './api'
import {
  ArrowLeft,
  ArrowRight,
  Checkmark,
  Folder,
  KindIcon,
  Switch,
  IconBtn,
  Overlay,
  labels,
  icons,
  Check,
  SquareStack,
  type AppProps,
} from './ui'
type Recommendation = { topic: Topic; count: number; examples: string[] }
const steps = [
  ['选位置', '从哪里接收文件？', '只看所选目录的第一层。已有文件先预览，新文件按设置处理。'],
  ['定去向', '放到哪里？', '修改接收位置或子目录。接收文件不会授予整理目录内部的权限。'],
  ['自动程度', '哪些事可以交给 拾序 · Sift？', '可以随时调整。项目、未知文件夹和冲突文件默认保留原位。'],
  ['本机识别', '让文件名说清内容', '本机读取只用于识别标题和主题。你可以随时关掉它。'],
  ['确认样例', '教它判断下一份文件', '明确允许的类型可以按原名移动。智能模式会优先使用你确认的归组样例。'],
  ['只读试跑', '确认未来的去向', '这次只生成计划，不移动文件。启用后，已有文件仍须单独确认。'],
]
const policies: { mode: Mode; ex: string; desc: string }[] = [
  {
    mode: 'rules',
    desc: '只自动执行你在去向中勾选的文件类型，保留原名。',
    ex: '匹配格式的图片 → 图片文件夹',
  },
  {
    mode: 'smart',
    desc: '用你确认的样例命名和入组。含义相近的文件也会推荐去向，等你核对。',
    ex: '试卷 D 卷 → 归入已确认的试卷组',
  },
  { mode: 'preview', desc: '自动识别并列出建议，每一批都由你决定是否移动。', ex: '只显示新名称和目标路径' },
]
const toggleIn = (list: string[], p: string) =>
  list.includes(p) ? list.filter((x) => x !== p) : [...list, p]
const folderIcon = (i: number) =>
  [ArrowDownToLine, Monitor, icons.document, icons.image, icons.music, icons.video][i] ?? Folder
const pretty = (p: string, s: Snapshot) => (s.lab ? readable(p, s) : p)
export function TopicForm({
  s,
  c,
  initial,
  save,
  close,
  pick,
}: {
  s: Snapshot
  c: Config
  initial?: Topic
  save: (t: Topic) => void
  close: () => void
  pick: () => Promise<string | null>
}) {
  const base = c.routes.find((r) => r.kind === 'document' && r.enabled) ?? c.routes.find((r) => r.enabled)
  const [t, set] = useState<Topic>(
    initial ?? {
      anchor: '',
      source: c.sources[0],
      extensions: 'pdf,docx,txt',
      exclude: '',
      root: base?.root ?? s.places[2].path,
      folder: '',
      rename: false,
      enabled: true,
    },
  )
  const edit = (v: Partial<Topic>) => set((t) => ({ ...t, ...v }))
  return (
    <Overlay title={initial ? '编辑归组样例' : '新增归组样例'} close={close}>
      <div className="form-grid">
        <label className="full">
          文件名或标题必须包含
          <input
            autoFocus
            maxLength={64}
            value={t.anchor}
            placeholder="例如，线性代数期末模拟试卷"
            onChange={(e) => edit({ anchor: e.target.value })}
          />
        </label>
        <label>
          只接收此来源
          <select value={t.source} onChange={(e) => edit({ source: e.target.value })}>
            {c.sources.map((p) => (
              <option key={p} value={p}>
                {readable(p, s)}
              </option>
            ))}
          </select>
        </label>
        <label>
          允许的扩展名
          <input value={t.extensions} onChange={(e) => edit({ extensions: e.target.value })} />
        </label>
        <label className="full">
          遇到这些词时跳过
          <input
            placeholder="例如，答案、题源、讲义"
            value={t.exclude}
            onChange={(e) => edit({ exclude: e.target.value })}
          />
        </label>
        <label className="full">
          接收目录
          <button
            className="input-row"
            onClick={async () => {
              const p = await pick()
              if (p) edit({ root: p })
            }}
          >
            <Folder size={17} />
            <span>{pretty(t.root, s)}</span>
            <ChevronRight size={16} />
          </button>
        </label>
        <label className="full">
          子目录，可留空
          <input
            placeholder="学习\线性代数\期末模拟试卷"
            value={t.folder}
            onChange={(e) => edit({ folder: e.target.value })}
          />
        </label>
      </div>
      <div className="switch-line">
        <div>
          <strong>按标题命名</strong>
          <p>
            {c.smartNames
              ? '只适用于 004、0041、download、download(2) 这类完整原名。'
              : '先在本机识别中允许标题命名。'}
          </p>
        </div>
        <Switch
          label="样例自动命名"
          disabled={!c.smartNames}
          on={t.rename}
          toggle={(v) => edit({ rename: v })}
        />
      </div>
      <p className="hint">
        符合「{t.anchor || '主题词'}」且没有排除词 → {readable(join(t.root, t.folder), s)}
        。不符合时不会套用此样例。
      </p>
      <div className="actions">
        <button className="secondary" onClick={close}>
          取消
        </button>
        <button
          className="primary"
          disabled={t.anchor.trim().length < 2 || !t.root || !t.extensions.trim() || !t.source}
          onClick={() => save({ ...t, anchor: t.anchor.trim() })}
        >
          保存到设置
          <Check size={16} />
        </button>
      </div>
    </Overlay>
  )
}
export function Setup({
  s,
  task,
  go,
  notify,
  refresh,
  first,
  back,
  record,
  initialTopic,
}: {
  first: number
  back: () => void
  record: (d: { config: Config; step: number }) => void
  initialTopic?: Topic
} & AppProps) {
  const [step, setStep] = useState(first)
  const [c, update] = useState<Config>(() => structuredClone(s.draft?.config ?? s.config))
  const [edit, setEdit] = useState<number | null>(initialTopic ? -1 : null)
  const [seed, setSeed] = useState<Topic | undefined>(initialTopic)
  const [found, setFound] = useState<Recommendation[] | null>(null)
  const [finding, setFinding] = useState(false)
  const [discoveryError, setDiscoveryError] = useState('')
  const [discoverAgain, retry] = useState(0)
  const [match, searchGroups] = useState('')
  const [shownGroups, more] = useState(8)
  const [trialPage, setTrialPage] = useState(0)
  const [trialQuery, setTrialQuery] = useState('')
  const [trialScope, scope] = useState<'all' | 'auto' | 'check' | 'protected'>('all')
  const suggestions = useMemo(
    () =>
      found?.filter(({ topic, examples }) =>
        [topic.anchor, topic.folder, ...examples]
          .join(' ')
          .toLowerCase()
          .includes(match.trim().toLowerCase()),
      ) ?? [],
    [found, match],
  )
  const [trial, setTrial] = useState<Scan | null>(null)
  const [reviewed, confirm] = useState(false)
  const [seen, visit] = useState(() => steps.map((_, i) => i <= first || s.active))
  const [withReading, setRead] = useState(false)
  const body = useRef<HTMLDivElement>(null)
  const change = (p: Partial<Config>) => {
    if (p.sources || p.routes || p.mode) setFound(null)
    update((prev) => ({ ...prev, ...p }))
    setTrial(null)
    confirm(false)
  }
  const route = (idx: number, r: Partial<Route>) =>
    change({ routes: c.routes.map((v, i) => (i === idx ? { ...v, ...r } : v)) })
  const topic = (idx: number, t: Partial<Topic>) =>
    change({ topics: c.topics.map((v, i) => (i === idx ? { ...v, ...t } : v)) })
  const pick = async () => {
    try {
      return await call<string | null>('pick')
    } catch (e) {
      notify(String(e))
      return null
    }
  }
  const pickSource = async () => {
    const path = await pick()
    if (path && !c.sources.includes(path)) change({ sources: [...c.sources, path] })
  }
  const all = useMemo(
    () => [
      ...s.places,
      ...c.sources
        .filter((p) => !s.places.some((pl) => pl.path === p))
        .map((path) => ({ name: basename(path), available: true, path })),
    ],
    [c.sources, s.places],
  )
  const auto = c.routes.filter((r) => r.enabled && r.auto && r.kind !== 'other')
  const stepValid = [
    !!c.sources.length,
    c.routes.some((r) => r.enabled) && c.routes.every((r) => !r.enabled || r.root),
    true,
    true,
    c.topics
      .filter((t) => t.enabled)
      .every((t) => c.sources.includes(t.source) && (!t.rename || c.smartNames)),
    !!trial && reviewed,
  ]
  const trialRows = useMemo(
    () =>
      trial?.items.filter((i) => {
        const safe = i.directory || ['held', 'waiting', 'protected'].includes(i.state)
        if (
          (trialScope === 'protected' && !safe) ||
          (trialScope === 'auto' && !i.automatic) ||
          (trialScope === 'check' && (safe || i.automatic))
        )
          return false
        return [i.name, i.group, i.to, i.reason, i.insight.title]
          .join(' ')
          .toLowerCase()
          .includes(trialQuery.trim().toLowerCase())
      }) ?? [],
    [trial, trialQuery, trialScope],
  )
  const lastPage = Math.max(1, Math.ceil(trialRows.length / 24))
  // Only propose name-based examples. Each must be reviewed and explicitly enabled.
  useEffect(() => {
    if (step !== 4 || c.mode === 'rules' || !stepValid[4] || (initialTopic && discoverAgain === 0)) return
    let live = true
    setFinding(true)
    setDiscoveryError('')
    setFound(null)
    void call<Recommendation[]>('discover', { config: c })
      .then((r) => {
        if (live) setFound(r)
      })
      .catch((e) => {
        if (live) setDiscoveryError(String(e))
      })
      .finally(() => {
        if (live) setFinding(false)
      })
    return () => {
      live = false
    }
  }, [step, discoverAgain])
  const move = (i: number) => {
    if (i < 0) {
      back()
      return
    }
    if (i > step && !stepValid[step]) return
    visit((prev) => prev.map((v, n) => n === i || v))
    setStep(i)
    body.current?.scrollTo(0, 0)
  }
  useEffect(() => {
    record({ config: c, step })
    const timer = setTimeout(() => {
      call('save_draft', { draft: { config: c, step } }).catch((e) => notify(String(e)))
    }, 350)
    return () => clearTimeout(timer)
  }, [c, step])
  async function simulate() {
    await task(
      '正在只读试跑',
      () => call<Scan>('trial', { config: c, limit: withReading && c.readContent ? 6 : 0 }),
      (result) => {
        setTrial(result)
        setTrialPage(0)
        setTrialQuery('')
        scope('all')
        confirm(false)
        body.current?.scrollTo(0, 0)
      },
    )
  }
  async function finish() {
    if (!trial || !reviewed) return
    await task(
      '正在建立文件基线',
      async () => {
        await call('activate', { config: c, token: trial.token, confirmed: seen })
        await refresh()
      },
      () => {
        notify(c.mode === 'preview' ? '已启用只读建议，现有文件未动' : '设置已生效，现有文件未动')
        go('home')
      },
    )
  }
  const sample = c.routes.find((r) => r.enabled && r.auto) ?? c.routes.find((r) => r.enabled)
  const ex = sample
    ? {
        document: '报告.pdf',
        image: '课堂截图.png',
        video: '演示.mp4',
        software: '工具包.zip',
        music: '录音.m4a',
        other: '笔记.dat',
      }[sample.kind]
    : ''
  const template = (r: Route) => (r.folder ? readable(join(r.root, r.folder), s) : readable(r.root, s))
  return (
    <section className="workspace wizard">
      <div className="page-shell setup-shell" key="setup">
        <div className="pane-title">
          <IconBtn icon={ArrowLeft} label={step ? '上一步' : '返回圆环'} onClick={() => move(step - 1)} />
          <div className="crumbs">
            {steps.map(([text], i) => (
              <button
                key={text}
                onClick={() => move(i)}
                aria-current={i === step ? 'step' : undefined}
                disabled={!seen[i] && i > step}
                className={i === step ? 'at' : i < step ? 'past' : ''}
              >
                <i>{i < step ? <Check size={11} strokeWidth={3} /> : i + 1}</i>
                <span>{text}</span>
              </button>
            ))}
          </div>
          <span className="step-number">0{step + 1} / 06</span>
        </div>
        <div className="setup-heading" key={'title' + step}>
          <h1>{steps[step][1]}</h1>
          <p>{steps[step][2]}</p>
        </div>
        <div ref={body} className="pane-scroll setup-scroll">
          <div key={step} className="step-body">
            {step === 0 && (
              <>
                {all.map((p, i) => {
                  const Icon = folderIcon(i)
                  const chosen = c.sources.includes(p.path)
                  return (
                    <button
                      className={'place-row ' + (chosen ? 'checked' : '')}
                      key={p.path + i}
                      disabled={!p.available}
                      onClick={() => change({ sources: toggleIn(c.sources, p.path) })}
                    >
                      <Icon size={21} />
                      <strong>{p.name}</strong>
                      <span title={p.path}>{p.available ? pretty(p.path, s) : '未找到此系统目录'}</span>
                      <Checkmark on={chosen} />
                    </button>
                  )
                })}
                <button className="add-link" onClick={pickSource}>
                  <FolderPlus size={18} />
                  添加其他本地文件夹
                </button>
                <div className="hintline">
                  <ShieldCheck size={16} />
                  回收站只提供系统入口，不会参与自动整理。
                </div>
              </>
            )}
            {step === 1 && (
              <>
                <div className="route-head">
                  <span>接收类型</span>
                  <span>接收目录</span>
                  <span>子目录 · 可留空</span>
                  <span>自动移动</span>
                </div>
                {c.routes.map((r, i) => (
                  <div className={'route-row ' + (!r.enabled ? 'off' : '')} key={r.kind}>
                    <button className="route-name" onClick={() => route(i, { enabled: !r.enabled })}>
                      <Checkmark on={r.enabled} />
                      <KindIcon kind={r.kind} size={19} />
                      {labels[r.kind]}
                    </button>
                    <button
                      className="pick-root"
                      title={r.root}
                      disabled={!r.enabled}
                      onClick={async () => {
                        const val = await pick()
                        if (val) route(i, { root: val })
                      }}
                    >
                      <span>{r.root ? readable(r.root, s) : '选择目录'}</span>
                      <ChevronRight size={15} />
                    </button>
                    <input
                      disabled={!r.enabled}
                      placeholder="直接放在这里"
                      value={r.folder}
                      onChange={(e) => route(i, { folder: e.target.value })}
                      aria-label={labels[r.kind] + '子目录'}
                    />
                    {r.kind === 'other' ? (
                      <small>仅预览</small>
                    ) : (
                      <Switch
                        label={labels[r.kind] + '按类型自动移动'}
                        on={r.enabled && r.auto}
                        disabled={!r.enabled}
                        toggle={(auto) => route(i, { auto })}
                      />
                    )}
                  </div>
                ))}
                <div className="hintline">
                  <FolderOutput size={17} />
                  开启自动移动后，确认下载完成的文件可按类型原名归档。直接复制来的文件不会自动移动，跨盘只预览。
                </div>
              </>
            )}
            {step === 2 && (
              <>
                {policies.map(({ mode, desc, ex }) => (
                  <button
                    key={mode}
                    className={'policy ' + (c.mode === mode ? 'active' : '')}
                    onClick={() => change({ mode })}
                  >
                    <i />
                    <div>
                      <strong>
                        {modeNames[mode]}
                        {mode === 'smart' && <small>推荐</small>}
                      </strong>
                      <p>{desc}</p>
                    </div>
                    <span>{ex}</span>
                  </button>
                ))}
                <div className="switch-line">
                  <div>
                    <strong>给刚下载的文件留些时间</strong>
                    <p>到期后重新检查文件、目标和权限。直接复制或未检测到下载完成的文件只生成建议。</p>
                  </div>
                  <select
                    value={c.graceSecs}
                    aria-label="下载后等待时间"
                    onChange={(e) => change({ graceSecs: Number(e.target.value) })}
                  >
                    {[
                      [10, '10 秒'],
                      [60, '1 分钟'],
                      [300, '5 分钟'],
                      [900, '15 分钟'],
                      [3600, '1 小时'],
                      [86400, '1 天'],
                    ].map(([n, t]) => (
                      <option key={n} value={n}>
                        {t}
                      </option>
                    ))}
                  </select>
                </div>
              </>
            )}
            {step === 3 && c.mode === 'rules' && (
              <div className="hintline">
                <LockKeyhole size={16} />
                规则自动只参考名称和类型，此处的识别配置将在切回智能模式后使用。
              </div>
            )}
            {step === 3 && (
              <>
                <div className="switch-line large">
                  <div className="line-icon">
                    <Eye />
                  </div>
                  <div>
                    <strong>本机内容识别</strong>
                    <p>读取符合条件的文件开头、文档标题、扫描 PDF 或图片文字。仅在本机处理，不发送正文。</p>
                    <span className="micro">
                      {s.paddle ? 'PP-OCRv6 Tiny · 6.2 MB　+　' : ''}Windows OCR　
                      {s.ocr.length ? s.ocr.join(' · ') : '语言包不可用'}
                    </span>
                    {s.semantic && (
                      <p className="micro">
                        {s.semanticError
                          ? '中文语义暂时不可用，仍可按标题匹配'
                          : 'BGE 中文语义 · 约 24 MB · CPU 按需识别，闲置后释放'}
                      </p>
                    )}
                  </div>
                  <Switch
                    label="本机内容识别"
                    on={c.readContent}
                    toggle={(v) =>
                      change({
                        readContent: v,
                        keepIndex: v && c.keepIndex,
                        autoIndex: v && c.autoIndex,
                        mediaTags: v && c.mediaTags,
                        smartNames: v && c.smartNames,
                        topics: c.topics.map((t) => ({ ...t, rename: v && t.rename })),
                      })
                    }
                  />
                </div>
                <div className="switch-line large">
                  <div className="line-icon">
                    <PencilLine />
                  </div>
                  <div>
                    <strong>按清晰标题建议名称</strong>
                    <p>
                      为数字、截图、未命名或长串随机文件名建议清晰标题。自动改名限定于下一步明确授权的样例。
                    </p>
                  </div>
                  <Switch
                    label="按标题建议命名"
                    on={c.smartNames}
                    disabled={!c.readContent}
                    toggle={(v) =>
                      change({
                        smartNames: v,
                        topics: c.topics.map((t) => ({ ...t, rename: v && t.rename })),
                      })
                    }
                  />
                </div>
                {c.smartNames && (
                  <label className="annual-control">
                    <span>年报命名</span>
                    <select
                      aria-label="年报命名习惯"
                      value={c.reportStyle}
                      onChange={(e) => change({ reportStyle: e.target.value as Config['reportStyle'] })}
                    >
                      <option value="adaptive">优先沿用同一公司的历史习惯</option>
                      <option value="company">星河科技_2025_年度报告.pdf</option>
                      <option value="year">2025_星河科技_年度报告.pdf</option>
                      <option value="short">2025 年报.pdf</option>
                    </select>
                    <small>保留摘要与修订标记</small>
                  </label>
                )}
                <div className="switch-line large">
                  <div className="line-icon">
                    <History />
                  </div>
                  <div>
                    <strong>从归档历史学习</strong>
                    <p>
                      同一来源、项目和格式的两份资料放进同一目录后，建议下一份也放在那里。只做建议，已撤销的记录不参与。
                    </p>
                  </div>
                  <Switch
                    label="从归档历史学习"
                    on={c.useHistory}
                    toggle={(useHistory) => change({ useHistory })}
                  />
                </div>
                <div className="switch-line large">
                  <div className="line-icon">
                    <Music2 />
                  </div>
                  <div>
                    <strong>识别音乐标签与拍摄时间</strong>
                    <p>
                      读取 MP3、FLAC 的曲名、艺人和专辑，或 JPEG
                      的原始拍摄时间。按专辑或年月建议归组，确认后才移动。
                    </p>
                  </div>
                  <Switch
                    label="识别音乐标签与拍摄时间"
                    disabled={!c.readContent}
                    on={c.mediaTags}
                    toggle={(mediaTags) => change({ mediaTags })}
                  />
                </div>
                <div className="switch-line large">
                  <div className="line-icon">
                    <ScanText />
                  </div>
                  <div>
                    <strong>打开预览时自动识别</strong>
                    <p>进入存量预览时，在后台补读符合条件的文件。可随时暂停，识别不会移动原件。</p>
                  </div>
                  <Switch
                    label="打开预览时自动识别"
                    disabled={!c.readContent}
                    on={c.autoIndex}
                    toggle={(autoIndex) => change({ autoIndex })}
                  />
                </div>
                <div className="switch-line large">
                  <div className="line-icon">
                    <Database />
                  </div>
                  <div>
                    <strong>保留本机标题索引</strong>
                    <p>
                      本机保存路径、有效标题和封面颜色，重启后可接着识别。可在设置中清除，重新启用配置会清空索引。
                    </p>
                  </div>
                  <Switch
                    label="保留本机标题索引"
                    disabled={!c.readContent}
                    on={c.keepIndex}
                    toggle={(keepIndex) => change({ keepIndex })}
                  />
                </div>
                <div className="mini-example">
                  <KindIcon kind="document" size={23} />
                  <span>004.pdf</span>
                  <ArrowRight size={16} />
                  <b>{c.smartNames ? '星河科技_2025_年度报告.pdf' : '保留原名 004.pdf'}</b>
                  <em>示例</em>
                </div>
                <div className="hintline">
                  <LockKeyhole size={16} />
                  内容识别关闭时，只参考文件名和格式。文件夹不会因为接收文件而被扫描。
                </div>
              </>
            )}
            {step === 4 && (
              <>
                {sample && (
                  <div className="sample-box">
                    <div className="mini-example">
                      <KindIcon kind={sample.kind} size={21} />
                      <strong>{ex}</strong>
                      <ArrowRight size={16} />
                      <span>{template(sample)}</span>
                      <em>{sample.auto && c.mode !== 'preview' ? '符合时自动' : '仅预览'}</em>
                    </div>
                    <div className="mini-example">
                      <Folder size={21} color="#bd8a1d" />
                      <strong>开源工程 / {ex}</strong>
                      <ArrowRight size={16} />
                      <span>文件夹内部保持原位</span>
                      <em>受保护</em>
                    </div>
                  </div>
                )}
                {c.mode !== 'rules' && (
                  <div className="discover">
                    <div className="discover-intro">
                      <div>
                        <strong>
                          {finding
                            ? '正在检查文件名…'
                            : found?.length
                              ? '发现 ' + found.length + ' 个可用资料组'
                              : '用已有文件教会拾序'}
                        </strong>
                        <p>只看已选来源的文件名，找出同一项目和课程的资料。</p>
                      </div>
                      <button
                        className="secondary"
                        disabled={!stepValid[4] || finding}
                        onClick={() => retry((n) => n + 1)}
                      >
                        <FolderSearch size={16} />
                        {finding ? '正在查找' : found ? '重新查找' : '发现资料组'}
                      </button>
                    </div>
                    {found !== null && !found.length && (
                      <p className="found-empty">
                        暂时没有发现重复出现的项目或课程。以后也可以从单个文件创建样例。
                      </p>
                    )}
                    {!!discoveryError && <p className="found-empty">{discoveryError}</p>}
                    {found && found.length > 8 && (
                      <div className="setup-filter">
                        <label className="batch-find">
                          <Search size={15} />
                          <input
                            type="search"
                            value={match}
                            placeholder="搜组名或样本名"
                            onChange={(e) => {
                              searchGroups(e.target.value)
                              more(8)
                            }}
                          />
                        </label>
                        <span>匹配 {suggestions.length} 组</span>
                      </div>
                    )}
                    {suggestions.slice(0, shownGroups).map(({ topic: t, count, examples }) => {
                      const added = c.topics.some((v) => t.anchor === v.anchor && t.source === v.source)
                      return (
                        <button
                          key={t.source + t.anchor}
                          className="discovered-set"
                          disabled={added}
                          onClick={() => {
                            setSeed(t)
                            setEdit(-1)
                          }}
                        >
                          <SquareStack size={21} />
                          <span className="info-lines">
                            <strong>
                              {t.anchor} · {count} 份
                            </strong>
                            <small title={examples.join('、')}>{examples.join('、')}</small>
                            <small>
                              {readable(t.source, s)} → {readable(join(t.root, t.folder), s)}
                            </small>
                          </span>
                          <span>{added ? '已添加' : '核对样例'}</span>
                          {added ? <Check size={17} /> : <ChevronRight size={17} />}
                        </button>
                      )
                    })}
                    {suggestions.length > shownGroups && (
                      <button className="plain accent show-next" onClick={() => more((n) => n + 16)}>
                        再显示 {Math.min(16, suggestions.length - shownGroups)} 组
                      </button>
                    )}
                  </div>
                )}
                <div className="topic-title">
                  <strong>专属归组样例</strong>
                  <span>{c.mode === 'rules' ? '规则自动下暂停样例匹配' : '仅在「尽量自动」中自动执行'}</span>
                </div>
                {c.topics.map((t, i) => (
                  <div key={i} className="sample-line">
                    <Switch
                      on={t.enabled}
                      label={'启用' + t.anchor}
                      toggle={(enabled) => topic(i, { enabled })}
                    />
                    <button className="info-lines" onClick={() => setEdit(i)}>
                      <strong>{t.anchor}</strong>
                      <small>
                        {t.extensions} → {template({ ...c.routes[0], root: t.root, folder: t.folder })} ·{' '}
                        {t.rename ? '按标题命名' : '原名入组'}
                      </small>
                    </button>
                    <IconBtn label="编辑样例" size={16} icon={PencilLine} onClick={() => setEdit(i)} />
                    <IconBtn
                      label="移除样例"
                      icon={Trash2}
                      size={16}
                      onClick={() => change({ topics: c.topics.filter((_, n) => i !== n) })}
                    />
                  </div>
                ))}
                <button
                  className="add-link"
                  onClick={() => {
                    setSeed(undefined)
                    setEdit(-1)
                  }}
                >
                  <Plus size={18} />
                  添加一个归组样例
                </button>
                <div className="hintline">
                  <ShieldCheck size={16} />
                  {!stepValid[4]
                    ? '部分样例来源已移除，请先调整或停用。'
                    : c.mode === 'preview'
                      ? '所有文件都会先给出预览。'
                      : auto.length
                        ? '原名自动移动范围为' +
                          auto.map((r) => labels[r.kind]).join('、') +
                          '，其他内容按样例或留待确认。'
                        : '没有选择自动移动的类型，未匹配样例时会留在原位。'}
                </div>
              </>
            )}
            {step === 5 && (
              <>
                {!trial ? (
                  <div className="trial-start">
                    <div className="summary-line">
                      <span>来源</span>
                      <strong>{c.sources.map((p) => readable(p, s)).join('、')}</strong>
                    </div>
                    <div className="summary-line">
                      <span>自动程度</span>
                      <strong>
                        {modeNames[c.mode]} · 等待{' '}
                        {c.graceSecs < 60 ? c.graceSecs + ' 秒' : c.graceSecs / 60 + ' 分钟'}
                      </strong>
                    </div>
                    <div className="summary-line">
                      <span>本机识别</span>
                      <strong>
                        {c.readContent && c.mode !== 'rules' ? '已允许读取标题和 OCR' : '只看名称与类型'}　
                        {c.smartNames && c.mode !== 'rules' ? '可建议新名' : '保留原名'}
                      </strong>
                    </div>
                    <div className="summary-line">
                      <span>归组方式</span>
                      <strong>
                        {c.routes.filter((r) => r.enabled).length} 类去向 ·{' '}
                        {c.topics.filter((t) => t.enabled).length} 条专属样例
                      </strong>
                    </div>
                    {c.mode !== 'rules' && (
                      <div className="summary-line">
                        <span>辅助识别</span>
                        <strong>
                          {[
                            c.useHistory && '参考手动归档',
                            c.readContent && c.autoIndex && '打开预览时识别',
                            c.readContent && c.mediaTags && '音乐与拍摄时间',
                            c.readContent && c.keepIndex && '保存本机索引',
                          ]
                            .filter(Boolean)
                            .join(' · ') || '关闭'}
                        </strong>
                      </div>
                    )}
                    {c.readContent && c.mode !== 'rules' && (
                      <button className="consent" onClick={() => setRead(!withReading)}>
                        <Checkmark on={withReading} />
                        本次试跑也读取最多 6 份支持的文件内容
                      </button>
                    )}
                    <p className="hintline">
                      <ShieldCheck size={16} />
                      试跑只检查以上来源的本层，默认使用文件名和元数据。不会写入来源或目标。
                    </p>
                    <p className="hintline">
                      <ShieldCheck size={16} />
                      启用后首页会按实际进度只提示一个下一步，可随时跳过或在设置中重新打开；引导不改授权和归档历史。
                    </p>
                  </div>
                ) : (
                  <>
                    <div className="scan-summary">
                      <b>{trial.total}</b> 项中，
                      <strong>{trial.items.filter((i) => i.automatic).length}</strong>{' '}
                      项若作为新下载可自动归档，<strong>{trial.folders}</strong> 个文件夹保持原位
                      <button
                        className="plain"
                        onClick={() => {
                          setTrial(null)
                          confirm(false)
                        }}
                      >
                        重新试跑
                      </button>
                    </div>
                    {trial.items.length === 0 && (
                      <p className="no-trial">位置可用，这里还没有文件。新文件会从启用后开始识别。</p>
                    )}
                    {trial.items.length > 24 && (
                      <div className="setup-filter trial-filter">
                        <label className="batch-find">
                          <Search size={15} />
                          <input
                            type="search"
                            value={trialQuery}
                            placeholder="搜索试跑清单"
                            onChange={(e) => {
                              setTrialQuery(e.target.value)
                              setTrialPage(0)
                            }}
                          />
                        </label>
                        <select
                          aria-label="筛选试跑结果"
                          value={trialScope}
                          onChange={(e) => {
                            scope(e.target.value as typeof trialScope)
                            setTrialPage(0)
                          }}
                        >
                          <option value="all">全部</option>
                          <option value="auto">可自动</option>
                          <option value="check">待核对</option>
                          <option value="protected">保持原位</option>
                        </select>
                        <span>{trialRows.length} 项</span>
                        <div className="pager">
                          <IconBtn
                            icon={ChevronLeft}
                            size={16}
                            disabled={trialPage === 0}
                            label="上一页试跑"
                            onClick={() => setTrialPage((n) => n - 1)}
                          />
                          <span>
                            {trialPage + 1} / {lastPage}
                          </span>
                          <IconBtn
                            icon={ChevronRight}
                            size={16}
                            disabled={trialPage + 1 >= lastPage}
                            label="下一页试跑"
                            onClick={() => setTrialPage((n) => n + 1)}
                          />
                        </div>
                      </div>
                    )}
                    {trial.items.length > 0 && !trialRows.length && (
                      <p className="no-trial">没有匹配项，试试其他名称或状态。</p>
                    )}
                    {trialRows.slice(trialPage * 24, trialPage * 24 + 24).map((i) => (
                      <div className="trial-row" key={i.id} title={i.from + ' → ' + (i.to ?? i.reason)}>
                        <KindIcon kind={i.kind} size={18} folder={i.directory} />
                        <strong>{i.name}</strong>
                        <ArrowRight size={14} />
                        <span>{i.to && i.state !== 'conflict' ? readable(i.to, s) : i.reason}</span>
                        <em>
                          {i.directory || ['held', 'protected', 'waiting'].includes(i.state)
                            ? '不动'
                            : i.automatic
                              ? '可自动'
                              : i.state === 'conflict'
                                ? '受限'
                                : '先核对'}
                        </em>
                      </div>
                    ))}
                    {trial.warnings.map((w) => (
                      <p key={w} className="hint">
                        {w}
                      </p>
                    ))}
                  </>
                )}
              </>
            )}
          </div>
        </div>
        <div className="setup-actions">
          {step === 5 && trial ? (
            <button className="consent" onClick={() => confirm(!reviewed)}>
              <Checkmark on={reviewed} />
              已核对范围，同意按此设置处理新文件
            </button>
          ) : (
            <span>
              {step === 0
                ? '已选择 ' + c.sources.length + ' 个来源'
                : step === 1
                  ? '开启 ' + c.routes.filter((r) => r.enabled).length + ' 类去向'
                  : step === 2
                    ? modeNames[c.mode]
                    : step === 3
                      ? c.mode === 'rules'
                        ? '仅在设备上处理'
                        : '下一步只读文件名，自动发现资料组'
                      : step === 4
                        ? '确认后仍可调整'
                        : '此操作不会移动文件'}
            </span>
          )}
          <div className="buttons">
            {step > 0 && (
              <button className="secondary" onClick={() => move(step - 1)}>
                上一步
              </button>
            )}
            {step < 5 ? (
              <button className="primary" disabled={!stepValid[step]} onClick={() => move(step + 1)}>
                {step === 4 ? '确认样例' : '下一步'}
                <ArrowRight size={17} />
              </button>
            ) : !trial ? (
              <button className="primary" onClick={simulate}>
                开始只读试跑
                <ArrowRight size={16} />
              </button>
            ) : (
              <button className="primary" disabled={!reviewed || !seen.every(Boolean)} onClick={finish}>
                {s.active ? '应用新设置' : '完成设置并启用'}
                <Check size={16} />
              </button>
            )}
          </div>
        </div>
      </div>
      {edit != null && (
        <TopicForm
          c={c}
          s={s}
          initial={edit === -1 ? seed : c.topics[edit]}
          pick={pick}
          close={() => setEdit(null)}
          save={(t) => {
            if (edit === -1) change({ topics: [...c.topics, t] })
            else topic(edit, t)
            setEdit(null)
          }}
        />
      )}
    </section>
  )
}
