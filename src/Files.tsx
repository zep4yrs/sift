import { useEffect, useMemo, useRef, useState } from 'react'
import {
  ArrowLeft,
  ArrowRight,
  ArrowUpRight,
  Check,
  Checkmark,
  Empty,
  FolderOpen,
  IconBtn,
  KindIcon,
  Overlay,
  Search,
  Undo2,
  X,
  kinds,
  labels,
  type AppProps,
} from './ui'
import {
  call,
  basename,
  dirname,
  readable,
  bytes,
  formatTime,
  canSelect,
  batchKey,
  statusNames,
  join,
  type Item,
  type Entry,
  type Scan,
  type Kind,
  type Topic,
  type Snapshot,
} from './api'
import {
  ChevronLeft,
  ChevronRight,
  Ellipsis,
  FileSearch,
  FolderInput,
  Library,
  RefreshCw,
  ScanText,
} from 'lucide-react'
type Filter = 'all' | Kind | 'folders' | 'conflict' | 'held' | 'ready'
export type FileProps = AppProps & {
  scope?: string
  undo: (ids: string[]) => void
  history: (filter?: string) => void
  review: (filter?: Kind | 'folders') => void
  teach: (topic: Topic) => void
  approve: (plans: Item[], isDir: boolean, after: () => Promise<void>) => void
}
function PathText({ p, s }: { p: string; s: Snapshot }) {
  return (
    <span className="path-text" title={p}>
      {readable(p, s)}
    </span>
  )
}
function Pager({
  count,
  page,
  setPage,
  size = 60,
}: {
  count: number
  page: number
  setPage: (page: number) => void
  size?: number
}) {
  const max = Math.ceil(count / size)
  if (max <= 1) return null
  return (
    <div className="pager">
      <IconBtn
        icon={ChevronLeft}
        label="上一页"
        size={16}
        disabled={!page}
        onClick={() => setPage(page - 1)}
      />
      <span>
        {page + 1} / {max}
      </span>
      <IconBtn
        icon={ChevronRight}
        label="下一页"
        size={16}
        disabled={page + 1 >= max}
        onClick={() => setPage(page + 1)}
      />
    </div>
  )
}
function SearchBox({
  value,
  change,
  placeholder,
  auto = false,
}: {
  value: string
  change: (s: string) => void
  placeholder: string
  auto?: boolean
}) {
  return (
    <div className="search-box">
      <Search size={17} />
      <input
        type="search"
        autoFocus={auto}
        placeholder={placeholder}
        value={value}
        onChange={(e) => change(e.target.value)}
      />
      {value && <IconBtn label="清空搜索" size={15} icon={X} onClick={() => change('')} />}
    </div>
  )
}
export function HistoryPage({
  s,
  go,
  task,
  undo,
  scope,
  search = false,
  review,
}: FileProps & { search?: boolean }) {
  const [directory, setDirectory] = useState(scope?.startsWith('dir:') ? scope.slice(4) : '')
  const [query, setQuery] = useState(!directory && scope && !kinds.includes(scope as Kind) ? scope : '')
  const [filter, setFilter] = useState(
    directory ? 'moved' : scope && kinds.includes(scope as Kind) ? scope : 'all',
  )
  const [page, setPage] = useState(0)
  const [detail, setDetail] = useState<Entry | null>(null)
  const [selected, select] = useState<Set<string>>(new Set())
  const list = useRef<HTMLDivElement>(null)
  const rows = useMemo(
    () =>
      s.entries.filter((r) => {
        if (directory && dirname(r.destination) !== directory) return false
        if (
          filter === 'undone'
            ? r.status !== 'undone'
            : filter === 'moved'
              ? r.status !== 'moved'
              : filter !== 'all' && r.kind !== filter
        )
          return false
        const searchText = [r.source, r.destination, r.group, r.reason, r.note, formatTime(r.time)]
          .join('\n')
          .toLowerCase()
        return query
          .trim()
          .toLowerCase()
          .split(/\s+/)
          .every((word) => searchText.includes(word))
      }),
    [query, filter, s.entries, directory],
  )
  const liveIds = rows.filter((i) => selected.has(i.id) && i.status === 'moved').map((i) => i.id)
  useEffect(() => {
    setPage(0)
    select(new Set())
  }, [query, filter, directory])
  useEffect(() => {
    list.current?.scrollTo(0, 0)
  }, [page, filter, query])
  const locate = (r: Entry) => task('', () => call('locate', { id: r.id, history: true }))
  const toggle = (id: string) =>
    select((prev) => {
      const next = new Set(prev)
      if (next.has(id)) next.delete(id)
      else next.add(id)
      return next
    })
  const all = rows.filter((r) => r.status === 'moved')
  const allOn = !!all.length && all.every((r) => selected.has(r.id))
  return (
    <section className="workspace">
      <div className="page-shell file-shell">
        <div className="files-title">
          <IconBtn icon={ArrowLeft} size={21} label="返回圆环" onClick={() => go('home')} />
          <h1>{search ? '找回文件' : '整理历史'}</h1>
          <span>{rows.length.toLocaleString()} 条</span>
          <SearchBox value={query} change={setQuery} auto={search} placeholder="搜索原名、现名或位置" />
        </div>
        <div className="filterbar">
          {directory && (
            <button className="selected" title={readable(directory, s)} onClick={() => setDirectory('')}>
              {basename(directory)}
              <X size={13} />
            </button>
          )}
          {[
            ['all', '全部'],
            ['moved', '已归档'],
            ['undone', '已撤销'],
          ].map(([v, label]) => (
            <button key={v} className={filter === v ? 'selected' : ''} onClick={() => setFilter(v)}>
              {label}
            </button>
          ))}
          <select
            value={kinds.includes(filter as Kind) ? filter : ''}
            aria-label="按类型筛选"
            onChange={(e) => setFilter(e.target.value || 'all')}
          >
            <option value="">文件类型</option>
            {kinds.map((k) => (
              <option value={k} key={k}>
                {labels[k]}
              </option>
            ))}
          </select>
          <span className="grow" />
          <button className="plain" onClick={() => review()}>
            <FileSearch size={16} />
            查找未归档文件
          </button>
        </div>
        <div className="list-head history-grid">
          <button
            disabled={!all.length}
            onClick={() => select(new Set(allOn ? [] : all.map((i) => i.id)))}
            aria-label="选择全部可撤销记录"
          >
            <Checkmark on={allOn} />
          </button>
          <span>文件 / 原名</span>
          <span>归档去向</span>
          <span>操作时间</span>
          <span>状态</span>
          <span />
        </div>
        <div className="pane-scroll file-list" ref={list}>
          {rows.length === 0 ? (
            <Empty
              heading={query ? '没有找到相符记录' : '这里还没有整理记录'}
              detail={
                query
                  ? '可以缩短关键词，或到存量预览中查看原文件。'
                  : '完成归档后，原名和最终去向都会留在这里。'
              }
            >
              <button className="secondary" onClick={() => review()}>
                查看存量
              </button>
            </Empty>
          ) : (
            rows.slice(page * 60, page * 60 + 60).map((r) => (
              <div
                key={r.id}
                className={
                  'file-line history-grid ' + (selected.has(r.id) && r.status === 'moved' ? 'ticked' : '')
                }
              >
                <button
                  onClick={() => toggle(r.id)}
                  disabled={r.status !== 'moved'}
                  aria-label={'选择 ' + basename(r.source)}
                >
                  <Checkmark on={selected.has(r.id) && r.status === 'moved'} />
                </button>
                <button className="file-identity" onClick={() => setDetail(r)}>
                  <KindIcon kind={r.kind} folder={r.directory} />
                  <span className="info-lines">
                    <strong title={basename(r.destination)}>{basename(r.destination)}</strong>
                    <small>
                      {basename(r.source) === basename(r.destination)
                        ? r.group || r.reason
                        : '原名 ' + basename(r.source)}
                    </small>
                  </span>
                </button>
                <button className="line-path" onClick={() => locate(r)}>
                  <PathText p={dirname(r.status === 'undone' ? r.source : r.destination)} s={s} />
                  <ArrowUpRight size={14} />
                </button>
                <small>{formatTime(r.time)}</small>
                <span className={'state ' + r.status}>
                  {r.status === 'undone'
                    ? '已撤销'
                    : r.status === 'moved'
                      ? r.automatic
                        ? '自动归档'
                        : '已归档'
                      : '需复核'}
                </span>
                <IconBtn icon={Ellipsis} label="查看记录详情" size={18} onClick={() => setDetail(r)} />
              </div>
            ))
          )}
        </div>
        <div className="bottom-actions">
          <span>
            {liveIds.length
              ? '选中了 ' + liveIds.length + ' 项'
              : '点击文件名查看依据，点击去向在资源管理器中定位'}
          </span>
          <Pager page={page} setPage={setPage} count={rows.length} />
          <div className="buttons">
            <button disabled={!liveIds.length} className="primary" onClick={() => undo(liveIds)}>
              <Undo2 size={16} />
              撤销所选
            </button>
          </div>
        </div>
      </div>
      {detail && (
        <Overlay title="归档记录" close={() => setDetail(null)}>
          <div className="detail-title">
            <KindIcon kind={detail.kind} size={28} folder={detail.directory} />
            <strong>{basename(detail.destination)}</strong>
          </div>
          <dl className="details">
            <dt>原位置</dt>
            <dd>{detail.source}</dd>
            <dt>归档去向</dt>
            <dd>{detail.destination}</dd>
            <dt>依据</dt>
            <dd>{detail.reason}</dd>
            <dt>时间</dt>
            <dd>{new Date(detail.time).toLocaleString()}</dd>
            {detail.reverted && (
              <>
                <dt>已撤销</dt>
                <dd>{new Date(detail.reverted).toLocaleString()}</dd>
              </>
            )}
            {detail.note && (
              <>
                <dt>备注</dt>
                <dd>{detail.note}</dd>
              </>
            )}
          </dl>
          <div className="actions">
            {detail.status === 'moved' && (
              <button
                className="secondary"
                onClick={() => {
                  setDetail(null)
                  undo([detail.id])
                }}
              >
                <Undo2 size={16} />
                撤销此项
              </button>
            )}
            <button className="primary" onClick={() => locate(detail)}>
              在资源管理器中定位
              <ArrowUpRight size={16} />
            </button>
          </div>
        </Overlay>
      )}
    </section>
  )
}
function ItemDetail({
  item,
  s,
  close,
  task,
  customized,
  teach,
  approve,
  after,
  peers,
  deep,
}: {
  item: Item
  peers: Item[]
  deep: (i: Item) => void
  s: Snapshot
  close: () => void
  customized: (p: Item) => void
  after: () => Promise<void>
} & Pick<FileProps, 'task' | 'teach' | 'approve' | 'notify'>) {
  const options = [
    ...new Set([
      ...s.config.routes.filter((r) => r.enabled).map((r) => r.root),
      ...s.config.topics.filter((t) => t.enabled).map((t) => t.root),
    ]),
  ]
  const dest = item.to ? dirname(item.to) : ''
  const root = options.find((r) => dest === r || dest.startsWith(r + '\\')) ?? options[0] ?? ''
  const [target, setTarget] = useState(root)
  const [folder, setFolder] = useState(
    dest.startsWith(root) ? dest.slice(root.length).replace(/^\\/, '') : '',
  )
  const [name, setName] = useState(item.to ? basename(item.to) : item.name)
  const [checked, setChecked] = useState<Item | null>(null)
  const canRead =
    s.vision &&
    s.config.mode !== 'rules' &&
    s.config.readContent &&
    item.size > 0 &&
    item.size <= 24 * 1024 * 1024 &&
    !item.directory &&
    !['protected', 'waiting', 'held'].includes(item.state) &&
    /\.(pdf|png|tiff?|heic|webp|bmp|jpe?g)$/i.test(item.name)
  const editable = item.directory || !['protected', 'waiting'].includes(item.state)
  const [hasChanged, mark] = useState(false)
  const check = async () => {
    const op = item.directory ? 'inspect_dir' : 'customize'
    await task(
      item.directory ? '检查目录结构' : '核对原名与去向',
      () =>
        call<Item>(
          op,
          item.directory
            ? { id: item.id, target, folder }
            : { choice: { id: item.id, keepName: false, customName: name, target, folder } },
        ),
      (p) => {
        setChecked(p)
        mark(false)
      },
    )
  }
  const example = () => {
    const raw = (item.insight.bundle || item.insight.title || item.name.replace(/\.[^.]+$/, ''))
      .replace(/[_\s-]*[A-Z]卷$/, '')
      .replace(/[\\/*?|]/g, '')
      .slice(0, 64)
    const related = item.insight.bundle
      ? peers.filter(
          (p) => p.insight.bundle === item.insight.bundle && dirname(p.from) === dirname(item.from),
        )
      : [item]
    const extensions = Array.from(
      new Set(related.map((p) => p.name.split('.').at(-1)?.toLowerCase()).filter(Boolean)),
    ).join(', ')
    teach({
      anchor: raw,
      source: dirname(item.from),
      root: target,
      folder,
      extensions,
      exclude: raw.includes('试卷') ? '答案、讲义、题源、解析' : '',
      enabled: true,
      rename: !!item.insight.suggestion && s.config.smartNames,
    })
  }
  const submit = checked ?? item
  return (
    <Overlay title={item.directory ? '文件夹保护' : '核对文件'} close={close}>
      <div className="detail-title">
        <KindIcon kind={item.kind} size={25} folder={item.directory} />
        <strong>{item.name}</strong>
        <IconBtn
          label="定位原件"
          icon={FolderOpen}
          onClick={() => task('', () => call('locate', { id: item.id, history: false }))}
        />
      </div>
      <dl className="details">
        <dt>来源</dt>
        <dd>
          {readable(dirname(item.from), s)}
          {!item.directory && ' · ' + bytes(item.size)}
        </dd>
        <dt>当前判断</dt>
        <dd>{item.reason}</dd>
        {item.insight.title && (
          <>
            <dt>识别标题</dt>
            <dd>{item.insight.title}</dd>
          </>
        )}
        {item.insight.origin && (
          <>
            <dt>本机识别</dt>
            <dd>{item.insight.origin}</dd>
          </>
        )}
        {item.insight.evidence && !item.reason.includes(item.insight.evidence) && (
          <>
            <dt>识别依据</dt>
            <dd>{item.insight.evidence}</dd>
          </>
        )}
        {item.group && (
          <>
            <dt>建议分组</dt>
            <dd>{item.group}</dd>
          </>
        )}
      </dl>
      {canRead && !item.insight.origin.includes('GLM-OCR') && (
        <div className="deep-choice">
          <div>
            <b>标题看不清？</b>
            <small>用本机视觉模型重读首页上部，仅供核对。</small>
          </div>
          <button
            className="secondary"
            onClick={() => {
              close()
              deep(item)
            }}
          >
            <ScanText size={16} />
            GLM-OCR 复核
          </button>
        </div>
      )}
      {editable && (
        <>
          {!item.directory && (
            <label className="field">
              归档名称
              <button
                className="inline-link"
                onClick={() => {
                  setName(item.name)
                  mark(true)
                }}
              >
                保留原名
              </button>
              <input
                value={name}
                onChange={(e) => {
                  setName(e.target.value)
                  mark(true)
                }}
              />
            </label>
          )}
          <div className="form-grid">
            <label>
              接收位置
              <select
                value={target}
                onChange={(e) => {
                  setTarget(e.target.value)
                  mark(true)
                }}
              >
                {options.map((p) => (
                  <option key={p} value={p}>
                    {readable(p, s)}
                  </option>
                ))}
              </select>
            </label>
            <label>
              子目录
              <input
                value={folder}
                placeholder="可留空"
                onChange={(e) => {
                  setFolder(e.target.value)
                  mark(true)
                }}
              />
            </label>
          </div>
          <p className="target-preview">
            <ArrowRight size={15} />
            {readable(join(target, folder, name), s)}
          </p>
          {item.directory ? (
            <p className="hint">
              {checked && !hasChanged
                ? '整目录预检通过。确认时还会再次检查内部结构。'
                : '允许一次性检查内部名称和元数据。发现工程、软件、链接或受保护项时会停止，绝不拆开文件夹。'}
            </p>
          ) : (
            <button className="add-link" onClick={example}>
              <Library size={16} />
              {item.insight.bundle
                ? `沿用「${item.insight.bundle}」这组文件的整理方式`
                : '依据这份文件设置以后怎么归组'}
            </button>
          )}
        </>
      )}
      <div className="actions">
        <button className="secondary" onClick={close}>
          返回
        </button>
        {editable &&
          (hasChanged || (!checked && (item.directory || !canSelect(item))) ? (
            <button className="primary" onClick={check}>
              {item.directory ? '允许检查此文件夹' : '检查新去向'}
              <ArrowRight size={16} />
            </button>
          ) : (
            <button
              className="primary"
              onClick={() => {
                if (checked && !item.directory) customized(checked)
                close()
                approve([submit], item.directory, after)
              }}
            >
              {item.directory ? '确认整夹移动' : '仅本次采用'}
              <Check size={16} />
            </button>
          ))}
      </div>
    </Overlay>
  )
}
export function ReviewPage({
  s,
  scope,
  go,
  task,
  notify,
  refresh,
  teach,
  approve,
  pending = false,
}: FileProps & { pending?: boolean }) {
  const [scan, setScan] = useState<Scan | null>(null)
  const [filter, setFilter] = useState<Filter>((scope || 'all') as Filter)
  const [query, setQuery] = useState('')
  const [page, setPage] = useState(0)
  const [selected, select] = useState<Set<string>>(new Set())
  const [detail, show] = useState<Item | null>(null)
  const [activeGroup, setActiveGroup] = useState('')
  const list = useRef<HTMLDivElement>(null)
  const started = useRef(false)
  const reload = async (limit = 0) => {
    setActiveGroup('')
    select(new Set())
    if (pending) {
      await task(limit ? '正在本机识别待核对文件' : '正在更新待核对文件', async () => {
        await call('refresh_inbox', { limit })
        await refresh()
        select(new Set())
        setPage(0)
      })
      return
    }
    await task(
      limit ? '正在进行本机识别' : '正在检查目录本层',
      () => call<Scan>('scan', { limit }),
      (result) => {
        setScan(result)
        select(new Set())
        setPage(0)
      },
    )
  }
  useEffect(() => {
    if (!started.current) {
      started.current = true
      void reload()
    }
  }, [])
  const after = async () => {
    setActiveGroup('')
    select(new Set())
    if (!pending) {
      const next = await call<Scan>('scan', { limit: 0 })
      setScan(next)
      setPage(0)
    }
    await refresh()
  }
  const deep = async (item: Item) => {
    await task(
      'GLM-OCR 正在本机识别标题',
      async () => {
        const result = await call<Item>('deep_review', { id: item.id })
        if (pending) await refresh()
        else
          setScan((prev) =>
            prev ? { ...prev, items: prev.items.map((i) => (i.id === item.id ? result : i)) } : prev,
          )
        select((prev) => {
          const next = new Set(prev)
          next.delete(item.id)
          return next
        })
        return result
      },
      (result) => show(result),
    )
  }
  const items = pending ? s.inbox : (scan?.items ?? [])
  const matches = useMemo(
    () =>
      items.filter((i) => {
        if (
          filter === 'folders'
            ? !i.directory
            : filter === 'ready'
              ? !canSelect(i) || i.state === 'held'
              : filter === 'conflict'
                ? i.state !== 'conflict'
                : filter === 'held'
                  ? i.state !== 'held'
                  : filter !== 'all' && i.kind !== filter
        )
          return false
        const text = [i.name, i.group, i.to, i.insight.title, i.reason].join(' ').toLowerCase()
        return query
          .toLowerCase()
          .trim()
          .split(/\s+/)
          .every((v) => text.includes(v))
      }),
    [items, filter, query],
  )
  const groups = useMemo(() => {
    const buckets = new Map<string, Item[]>()
    for (const item of matches) {
      if (!canSelect(item) || item.state === 'held' || item.insight.uncertain || item.insight.conflict)
        continue
      const key = batchKey(item)
      if (!key) continue
      if (!buckets.has(key)) buckets.set(key, [])
      buckets.get(key)!.push(item)
    }
    return buckets
  }, [matches])
  const groupOptions = Array.from(groups)
    .filter(([, group]) => group.length >= 2)
    .sort((a, b) => b[1].length - a[1].length)
  const labelCounts = new Map<string, number>()
  for (const [, group] of groupOptions) {
    const label = group[0].group
    labelCounts.set(label, (labelCounts.get(label) ?? 0) + 1)
  }
  const rows = activeGroup ? (groups.get(activeGroup) ?? []) : matches
  const focusGroup = (key: string) => {
    setActiveGroup(key)
    setPage(0)
    select(new Set((groups.get(key) ?? []).map((item) => item.id)))
    list.current?.scrollTo(0, 0)
  }
  const shown = rows.slice(page * 60, page * 60 + 60)
  const ready = rows.filter((i) => canSelect(i) && i.state !== 'held')
  const allOn = ready.length > 0 && ready.every((i) => selected.has(i.id))
  const chosen = rows.filter((i) => selected.has(i.id) && canSelect(i))
  const together =
    chosen.length > 1 &&
    !!chosen[0]?.insight.bundle &&
    chosen.every(
      (i) => i.insight.bundle === chosen[0].insight.bundle && dirname(i.from) === dirname(chosen[0].from),
    )
  useEffect(() => {
    setPage(0)
    setActiveGroup('')
    select(new Set())
  }, [filter, query])
  useEffect(() => {
    list.current?.scrollTo(0, 0)
  }, [page, filter, query])
  const toggle = (id: string) =>
    select((prev) => {
      const next = new Set(prev)
      if (next.has(id)) next.delete(id)
      else next.add(id)
      return next
    })
  const keep = (hold: boolean) =>
    task(
      hold ? '正在记录例外' : '取消原位保护',
      async () => {
        await call('keep', { ids: chosen.map((i) => i.id), hold })
        await after()
      },
      () => notify(hold ? '已保留原位，不再自动归档这些文件' : '已解除对所选文件的例外'),
    )
  return (
    <section className="workspace">
      <div className="page-shell file-shell">
        <div className="files-title">
          <IconBtn icon={ArrowLeft} size={21} label="返回圆环" onClick={() => go('home')} />
          <h1>{pending ? '待核对' : '存量预览'}</h1>
          <span>{rows.length.toLocaleString()} 项</span>
          <SearchBox value={query} change={setQuery} placeholder="按名称、标题或分组查找" />
          <IconBtn icon={RefreshCw} label="重新扫描" onClick={() => reload()} size={18} />
        </div>
        <div className="filterbar">
          {(
            [
              ['all', '全部'],
              ['ready', '可归档'],
              ['conflict', '需处理'],
              ['held', '保留原位'],
              ...(!pending ? [['folders', '文件夹']] : []),
            ] as [Filter, string][]
          ).map(([k, label]) => (
            <button key={k} className={filter === k ? 'selected' : ''} onClick={() => setFilter(k)}>
              {label}
            </button>
          ))}
          <select
            value={kinds.includes(filter as Kind) ? filter : ''}
            aria-label="按类型筛选"
            onChange={(e) => setFilter((e.target.value || 'all') as Filter)}
          >
            <option value="">文件类型</option>
            {kinds.map((k) => (
              <option key={k} value={k}>
                {labels[k]}
              </option>
            ))}
          </select>
          <span className="grow" />
          {s.config.mode !== 'rules' && s.config.readContent && (
            <button
              className="plain accent"
              title="优先识别通用名称的文件，一批最多 24 份"
              onClick={() => reload(24)}
            >
              <ScanText size={16} />
              识别下一批标题
            </button>
          )}
        </div>
        {activeGroup ? (
          <div className="group-strip focused-group">
            <button onClick={() => focusGroup('')} aria-label="取消分组筛选">
              <X size={14} />
              {rows[0]?.group || '当前分组'}
              <b>{rows.length}</b>
            </button>
            {rows[0]?.to && (
              <span title={dirname(rows[0].to)}>
                {readable(dirname(rows[0].from), s)} → {readable(dirname(rows[0].to), s)}
              </span>
            )}
            <button className="clear-group" onClick={() => focusGroup('')}>
              查看全部
            </button>
          </div>
        ) : (
          groupOptions.length > 0 && (
            <div className="group-strip">
              <span>建议成组</span>
              {groupOptions.map(([key, group]) => {
                const first = group[0]
                const dest = readable(dirname(first.to!), s)
                const origin = readable(dirname(first.from), s)
                const duplicate = (labelCounts.get(first.group) ?? 0) > 1
                return (
                  <button
                    key={key}
                    title={'仅查看并选中这组文件 · ' + origin + ' → ' + dest}
                    onClick={() => focusGroup(key)}
                  >
                    <FolderInput size={14} />
                    {first.group}
                    {duplicate && (
                      <small>
                        {origin} → {dest}
                      </small>
                    )}
                    <b>{group.length}</b>
                  </button>
                )
              })}
            </div>
          )
        )}
        <div className="list-head review-grid">
          <button
            disabled={!ready.length}
            onClick={() => select(new Set(allOn ? [] : ready.map((i) => i.id)))}
            aria-label="选择全部可归档文件"
          >
            <Checkmark on={allOn} />
          </button>
          <span>原文件</span>
          <span>建议名称与去向</span>
          <span>判断依据</span>
          <span>状态</span>
          <span />
        </div>
        <div ref={list} className="pane-scroll file-list">
          {!rows.length ? (
            <Empty
              heading={
                query
                  ? '没有匹配结果'
                  : filter !== 'all'
                    ? '这里暂时没有文件'
                    : pending
                      ? '都核对完了'
                      : '这里还没有散件'
              }
              detail={pending ? '无需操作，可以返回圆环。' : '切换筛选条件或检查已授权的来源。'}
            >
              <button className="secondary" onClick={() => go('home')}>
                返回圆环
              </button>
            </Empty>
          ) : (
            shown.map((i) => (
              <div className={'file-line review-grid ' + (selected.has(i.id) ? 'ticked' : '')} key={i.id}>
                <button aria-label={'选择 ' + i.name} disabled={!canSelect(i)} onClick={() => toggle(i.id)}>
                  <Checkmark on={selected.has(i.id)} />
                </button>
                <button className="file-identity" onClick={() => show(i)}>
                  <KindIcon kind={i.kind} folder={i.directory} />
                  <span className="info-lines">
                    <strong title={i.name}>{i.name}</strong>
                    <small>
                      {i.directory ? '整目录 · 未展开' : bytes(i.size) + ' · ' + basename(dirname(i.from))}
                    </small>
                  </span>
                </button>
                <button className="info-lines" onClick={() => show(i)}>
                  {i.to ? (
                    <>
                      <strong title={i.to}>{basename(i.to)}</strong>
                      <small>{readable(dirname(i.to), s)}</small>
                    </>
                  ) : (
                    <small>{i.directory ? '不进入内部' : '原名原位'}</small>
                  )}
                </button>
                <button className="reason" onClick={() => show(i)} title={i.reason}>
                  {i.reason}
                </button>
                <span className={'state ' + i.state}>{statusNames[i.state]}</span>
                <IconBtn label={'核对 ' + i.name} icon={ChevronRight} size={17} onClick={() => show(i)} />
              </div>
            ))
          )}
        </div>
        <div className="bottom-actions">
          <span title={scan?.warnings.join('\n')}>
            {chosen.length
              ? '已选 ' + chosen.length + ' 项'
              : pending
                ? '存疑文件会保留原位'
                : (scan?.warnings.at(-1) ?? '只读预览 · 点击文件可调整去向')}
          </span>
          <Pager count={rows.length} page={page} setPage={setPage} />
          <div className="buttons">
            {together && (
              <button className="plain accent" onClick={() => show(chosen[0])}>
                <Library size={16} />
                记住这组
              </button>
            )}
            {!!chosen.length && (
              <button className="secondary" onClick={() => keep(filter !== 'held')}>
                {filter === 'held' ? '取消例外' : '保留原位'}
              </button>
            )}
            <button
              className="primary"
              disabled={!chosen.length}
              onClick={() => approve(chosen, false, after)}
            >
              确认归档{chosen.length ? ' ' + chosen.length + ' 项' : ''}
              <ArrowRight size={16} />
            </button>
          </div>
        </div>
      </div>
      {detail && (
        <ItemDetail
          key={detail.id}
          item={detail}
          peers={items}
          deep={deep}
          s={s}
          close={() => show(null)}
          after={after}
          customized={() => {}}
          task={task}
          teach={teach}
          approve={approve}
          notify={notify}
        />
      )}
    </section>
  )
}
