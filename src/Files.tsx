import { DossierBrowser } from './Batch'
import { FileDetail } from './Detail'
import { ModelInstaller } from './ModelInstaller'
import { ReviewTools } from './ReviewTools'
import {
  collectionKey,
  compileQuery,
  historyView,
  needsRecheck,
  needsReview,
  relatedVersions,
  undoFailed,
} from './library'
import { inheritSelection } from './preview'
import { useEffect, useMemo, useRef, useState } from 'react'
import {
  ArrowLeft,
  ArrowRight,
  ArrowUpRight,
  Check,
  Checkmark,
  Empty,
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
  canBulkSelect,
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
  CirclePause,
  CirclePlay,
  CircleStop,
  ScanText,
} from 'lucide-react'
type Filter = 'all' | Kind | 'folders' | 'conflict' | 'held' | 'ready'
export type FileProps = AppProps & {
  scope?: string
  undo: (ids: string[]) => void
  history: (filter?: string) => void
  review: (filter?: string) => void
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
function undoAdvice(cause: Entry['undoCause']) {
  switch (cause) {
    case 'occupied':
      return '先核对两份文件。移开或改名占位文件后，可以重试撤销。'
    case 'changed':
    case 'tree_changed':
    case 'digest_changed':
      return '先核对归档位置的内容，保留现在的版本。'
    case 'read_permission':
      return '需要在设置中允许本机读取内容，才能核对归档件。'
    case 'companion':
      return '请先核对同名配套文件，避免把它们拆开。'
    default:
      return '请核对原位置和归档位置，排除原因后再重试。'
  }
}
export function HistoryPage({
  s,
  go,
  task,
  undo,
  scope,
  search = false,
  review,
  refresh,
  notify,
}: FileProps & { search?: boolean }) {
  const reviewCount = s.entries.filter(needsReview).length
  const [collection, setCollection] = useState(scope?.startsWith('group:') ? scope.slice(6) : '')
  const [directory, setDirectory] = useState(scope?.startsWith('dir:') ? scope.slice(4) : '')
  const [query, setQuery] = useState(
    !directory && !collection && scope && scope !== 'conflict' && !kinds.includes(scope as Kind) ? scope : '',
  )
  const [filter, setFilter] = useState(
    scope === 'conflict'
      ? 'conflict'
      : directory || collection
        ? 'moved'
        : scope && kinds.includes(scope as Kind)
          ? scope
          : 'all',
  )
  useEffect(() => {
    if (filter === 'conflict' && reviewCount === 0) setFilter('all')
  }, [filter, reviewCount])
  const [page, setPage] = useState(0)
  const [detailId, setDetailId] = useState<string | null>(null)
  const detail = detailId ? s.entries.find((entry) => entry.id === detailId) : null
  const display = detail && historyView(detail)
  const setDetail = (entry: Entry | null) => setDetailId(entry?.id ?? null)
  const [selected, select] = useState<Set<string>>(new Set())
  const list = useRef<HTMLDivElement>(null)
  const intent = useMemo(() => compileQuery(query), [query])
  const versions = useMemo(() => (detail ? relatedVersions(s.entries, detail) : []), [detail, s.entries])
  const cluster = collection ? s.entries.find((e) => collectionKey(e) === collection) : null
  const rows = useMemo(
    () =>
      s.entries.filter((r) => {
        if (collection && collectionKey(r) !== collection) return false
        if (directory && dirname(r.destination) !== directory) return false
        if (
          filter === 'conflict'
            ? !needsReview(r)
            : filter === 'undone'
              ? r.status !== 'undone'
              : filter === 'moved'
                ? r.status !== 'moved'
                : filter !== 'all' && r.kind !== filter
        )
          return false
        return !query.trim() || intent.matches(r)
      }),
    [query, filter, s.entries, directory, collection, intent],
  )
  const liveIds = rows.filter((i) => selected.has(i.id) && i.status === 'moved').map((i) => i.id)
  useEffect(() => {
    setPage(0)
    select(new Set())
  }, [query, filter, directory, collection])
  useEffect(() => {
    list.current?.scrollTo(0, 0)
  }, [page, filter, query])
  const recheck = (r: Entry) =>
    task(
      '正在核对原位置和归档位置',
      async () => {
        const result = await call<Entry | { status: 'cancelled' }>('recheck', { id: r.id })
        await refresh()
        return result
      },
      (result) => {
        setDetail(result.status === 'cancelled' ? null : result)
        if (result.status === 'cancelled') notify('原件仍在原位，已取消未完成的归档')
        else if (needsRecheck(result)) notify('仍无法确认唯一位置，已保留两端文件')
        else if (result.status === 'moved') notify('原文件在归档位置，已更新记录')
        else if (result.status === 'undone') notify('原文件已回到原位，已更新记录')
      },
    )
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
        <div className={'files-title ' + (search ? 'recall-title' : '')}>
          <IconBtn icon={ArrowLeft} size={21} label="返回圆环" onClick={() => go('home')} />
          <h1>{search ? '找回文件' : '整理历史'}</h1>
          <span>{rows.length.toLocaleString()} 条</span>
          <SearchBox
            value={query}
            change={setQuery}
            auto={search}
            placeholder={search ? '按时间、项目、颜色或原名找回' : '搜索原名、现名或位置'}
          />
        </div>
        <div className="filterbar">
          {collection && cluster && (
            <button className="selected filter-project" onClick={() => setCollection('')}>
              {cluster.project || cluster.group || basename(dirname(cluster.destination))}
              <X size={13} />
            </button>
          )}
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
            ...(reviewCount || filter === 'conflict' ? [['conflict', '需复核 ' + reviewCount]] : []),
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
          <button className="plain" onClick={() => review(query.trim() ? 'q:' + query : undefined)}>
            <FileSearch size={16} />
            查找未归档文件
          </button>
        </div>
        {search && (
          <div className="search-cues">
            <Search size={15} />
            {query.trim() ? (
              <>
                <span>{intent.facets.length ? '已识别' : '匹配原名、现名、资料组和路径'}</span>
                {intent.facets.map((f) => (
                  <b key={f}>{f}</b>
                ))}
                {!s.config.keepIndex && intent.facets.some((f) => f.includes('封面')) && (
                  <em>需开启本机标题索引并识别文件</em>
                )}
              </>
            ) : (
              <>
                <span>试着搜</span>
                {['今天自动归档的文档', '试卷，不要答案', '大于 10 MB 的 PDF', '已撤销的图片'].map((q) => (
                  <button key={q} onClick={() => setQuery(q)}>
                    {q}
                  </button>
                ))}
              </>
            )}
            <span className="grow" />
            <small>{intent.byReverted ? '时间按撤销日计算' : '时间按归档日计算'}</small>
          </div>
        )}
        <div className="list-head history-grid">
          <button
            disabled={!all.length}
            onClick={() => select(new Set(allOn ? [] : all.map((i) => i.id)))}
            aria-label="选择全部可撤销记录"
          >
            <Checkmark on={allOn} partial={!allOn && selected.size > 0} />
          </button>
          <span>文件 / 原名</span>
          <span>记录位置</span>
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
                  ? '可以缩短关键词，或在「预览已有文件」中查找原件。'
                  : '完成归档后，原名和最终去向都会留在这里。'
              }
            >
              <button className="secondary" onClick={() => review(query.trim() ? 'q:' + query : undefined)}>
                查看存量
              </button>
            </Empty>
          ) : (
            rows.slice(page * 60, page * 60 + 60).map((r) => {
              const failed = undoFailed(r)
              const view = historyView(r)
              return (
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
                  <button className="file-identity" title="查看归档记录" onClick={() => setDetail(r)}>
                    <KindIcon kind={r.kind} folder={r.directory} />
                    <span className="info-lines">
                      <strong title={view.name}>{view.name}</strong>
                      {view.secondary && (
                        <small
                          className={failed ? 'undo-failed-reason' : undefined}
                          title={failed ? '撤销未完成：' + view.secondary : view.secondary}
                        >
                          {view.secondary}
                        </small>
                      )}
                    </span>
                  </button>
                  {view.location ? (
                    <button className="line-path" title="在资源管理器中定位" onClick={() => locate(r)}>
                      <PathText p={dirname(view.location)} s={s} />
                      <ArrowUpRight size={14} />
                    </button>
                  ) : (
                    <button className="line-path" onClick={() => setDetail(r)}>
                      核对两处位置
                      <ChevronRight size={14} />
                    </button>
                  )}
                  <small>{formatTime(view.time)}</small>
                  <button
                    className={'state ' + r.status + (failed ? ' undo-failed' : '')}
                    onClick={() => setDetail(r)}
                    aria-label={'查看状态说明，' + view.name + '，' + view.label}
                    title={view.description}
                    aria-description={view.description}
                  >
                    {view.label}
                  </button>
                  <IconBtn icon={Ellipsis} label="查看记录详情" size={18} onClick={() => setDetail(r)} />
                </div>
              )
            })
          )}
        </div>
        <div className="bottom-actions">
          <span>{liveIds.length > 0 && '选中了 ' + liveIds.length + ' 项'}</span>
          <Pager page={page} setPage={setPage} count={rows.length} />
          <div className="buttons">
            <button disabled={!liveIds.length} className="primary" onClick={() => undo(liveIds)}>
              <Undo2 size={16} />
              撤销所选
            </button>
          </div>
        </div>
      </div>
      {detail && display && (
        <Overlay title="归档记录" close={() => setDetail(null)}>
          <div className="detail-title">
            <KindIcon kind={detail.kind} size={28} folder={detail.directory} />
            <strong>{display.name}</strong>
          </div>
          <dl className="details">
            {undoFailed(detail) ? (
              <>
                <dt>撤销未完成</dt>
                <dd>{detail.undoError}</dd>
                <dt>处理建议</dt>
                <dd>{undoAdvice(detail.undoCause)}</dd>
              </>
            ) : (
              <>
                <dt>状态</dt>
                <dd>{needsRecheck(detail) && detail.note ? detail.note : display.description}</dd>
              </>
            )}
            <dt>原位置</dt>
            <dd>{detail.source}</dd>
            <dt>归档去向</dt>
            <dd>{detail.destination}</dd>
            {detail.project && (
              <>
                <dt>所属项目</dt>
                <dd>{detail.project}</dd>
              </>
            )}
            {detail.heading && (
              <>
                <dt>识别标题</dt>
                <dd>{detail.heading}</dd>
              </>
            )}
            {detail.tone && (
              <>
                <dt>封面主色</dt>
                <dd>{detail.tone}</dd>
              </>
            )}
            <dt>依据</dt>
            <dd>{detail.reason}</dd>
            <dt>记录时间</dt>
            <dd>{new Date(detail.time).toLocaleString()}</dd>
            {detail.reverted && (
              <>
                <dt>撤销时间</dt>
                <dd>{new Date(detail.reverted).toLocaleString()}</dd>
              </>
            )}
            {detail.note && !needsRecheck(detail) && (
              <>
                <dt>备注</dt>
                <dd>{detail.note}</dd>
              </>
            )}
            {undoFailed(detail) && detail.undoFailedAt && (
              <>
                <dt>失败时间</dt>
                <dd>{new Date(detail.undoFailedAt).toLocaleString()}</dd>
              </>
            )}
          </dl>
          {versions.length > 0 && (
            <div className="versions">
              <strong>可能相关的版本 · {versions.length}</strong>
              <p>依据文件名关联，未比对内容。不会自动覆盖或删除。</p>
              <div>
                {versions.map((v) => (
                  <button key={v.id} onClick={() => setDetail(v)}>
                    <span>{basename(v.destination)}</span>
                    <small>{formatTime(v.time)}</small>
                    <ChevronRight size={14} />
                  </button>
                ))}
              </div>
            </div>
          )}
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
                {detail.undoError ? '重试撤销' : '撤销此项'}
              </button>
            )}
            {needsRecheck(detail) ? (
              <button className="primary" onClick={() => recheck(detail)}>
                重新核对两端
              </button>
            ) : display.location ? (
              <button className="primary" onClick={() => locate(detail)}>
                在资源管理器中定位
                <ArrowUpRight size={16} />
              </button>
            ) : null}
          </div>
        </Overlay>
      )}
    </section>
  )
}
function ItemDetail({
  item: initial,
  s,
  close,
  task,
  customized,
  teach,
  approve,
  after,
  peers,
  notify,
  deep,
}: {
  item: Item
  peers: Item[]
  deep: (i: Item) => void
  s: Snapshot
  close: () => void
  customized: (previousId: string, next: Item) => void
  after: () => Promise<void>
} & Pick<FileProps, 'task' | 'teach' | 'approve' | 'notify'>) {
  const [current, setCurrent] = useState(initial)
  const options = [
    ...new Set([
      ...s.config.routes.filter((r) => r.enabled).map((r) => r.root),
      ...s.config.topics.filter((t) => t.enabled).map((t) => t.root),
    ]),
  ]
  const dest = current.to ? dirname(current.to) : ''
  const root = options.find((r) => dest === r || dest.startsWith(r + '\\')) ?? options[0] ?? ''
  const [target, setTarget] = useState(root)
  const [folder, setFolder] = useState(
    dest.startsWith(root) ? dest.slice(root.length).replace(/^\\/, '') : '',
  )
  const [name, setName] = useState(current.to ? basename(current.to) : current.name)
  const [checked, setChecked] = useState<Item | null>(null)
  const [installModel, showModel] = useState(false)
  const canRead =
    s.config.mode !== 'rules' &&
    s.config.readContent &&
    current.size > 0 &&
    current.size <= 24 * 1024 * 1024 &&
    !current.directory &&
    !['protected', 'waiting', 'held'].includes(current.state) &&
    /\.(pdf|png|tiff?|heic|webp|bmp|jpe?g)$/i.test(current.name)
  const editable = current.directory || !['protected', 'waiting'].includes(current.state)
  const [hasChanged, mark] = useState(false)
  const check = async () => {
    const op = current.directory ? 'inspect_dir' : 'customize'
    await task(
      current.directory ? '检查目录结构' : '核对原名与去向',
      () =>
        call<Item>(
          op,
          current.directory
            ? { id: current.id, target, folder }
            : { choice: { id: current.id, keepName: false, customName: name, target, folder } },
        ),
      (p) => {
        setChecked(p)
        if (p.id !== current.id) customized(current.id, p)
        setCurrent(p)
        mark(false)
      },
    )
  }
  const example = () => {
    const raw = (current.insight.bundle || current.insight.title || current.name.replace(/\.[^.]+$/, ''))
      .replace(/[_\s-]*[A-Z]卷$/, '')
      .replace(/[\\/*?|]/g, '')
      .slice(0, 64)
    const related = current.insight.bundle
      ? peers.filter(
          (p) => p.insight.bundle === current.insight.bundle && dirname(p.from) === dirname(current.from),
        )
      : [current]
    const extensions = Array.from(
      new Set(related.map((p) => p.name.split('.').at(-1)?.toLowerCase()).filter(Boolean)),
    ).join(', ')
    teach({
      anchor: raw,
      source: dirname(current.from),
      root: target,
      folder,
      extensions,
      exclude: raw.includes('试卷') ? '答案、讲义、题源、解析' : '',
      enabled: true,
      rename: !!current.insight.suggestion && s.config.smartNames,
    })
  }
  const submit = checked ?? current
  return (
    <FileDetail
      item={current}
      s={s}
      close={close}
      locate={() => task('', () => call('locate', { id: current.id, history: false }))}
      plan={
        <>
          <dl className="details">
            <dt>来源</dt>
            <dd>
              {readable(dirname(current.from), s)}
              {!current.directory && ' · ' + bytes(current.size)}
            </dd>
            <dt>当前判断</dt>
            <dd>{current.reason}</dd>
            {current.insight.title && (
              <>
                <dt>识别标题</dt>
                <dd>{current.insight.title}</dd>
              </>
            )}
            {current.insight.tone && (
              <>
                <dt>封面主色</dt>
                <dd>{current.insight.tone} · 仅供查找</dd>
              </>
            )}
            {current.insight.origin && (
              <>
                <dt>本机识别</dt>
                <dd>{current.insight.origin}</dd>
              </>
            )}
            {current.insight.evidence && !current.reason.includes(current.insight.evidence) && (
              <>
                <dt>识别依据</dt>
                <dd>{current.insight.evidence}</dd>
              </>
            )}
            {current.group && (
              <>
                <dt>建议分组</dt>
                <dd>{current.group}</dd>
              </>
            )}
          </dl>
          {canRead && !s.vision && (
            <div className="deep-choice">
              <div>
                <b>标题看不清？</b>
                <small>可选本机视觉复核，支持图片和扫描版 PDF。</small>
              </div>
              <button className="secondary" onClick={() => showModel(true)}>
                <ScanText size={16} />
                安装 GLM-OCR
              </button>
            </div>
          )}
          {installModel && (
            <ModelInstaller installed={s.vision} close={() => showModel(false)} notify={notify} />
          )}
          {canRead && s.vision && !current.insight.origin.includes('GLM-OCR') && (
            <div className="deep-choice">
              <div>
                <b>标题看不清？</b>
                <small>用本机视觉模型重读首页上部，仅供核对。</small>
              </div>
              <button
                className="secondary"
                onClick={() => {
                  close()
                  deep(current)
                }}
              >
                <ScanText size={16} />
                GLM-OCR 复核
              </button>
            </div>
          )}
          {editable && (
            <>
              {!current.directory && (
                <label className="field">
                  归档名称
                  <button
                    className="inline-link"
                    onClick={() => {
                      setName(current.name)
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
              {current.directory ? (
                <p className="hint">
                  {checked && !hasChanged
                    ? '整目录预检通过。确认时还会再次检查内部结构。'
                    : '允许一次性检查内部名称和元数据。发现工程、软件、链接或受保护项时会停止，绝不拆开文件夹。'}
                </p>
              ) : current.insight.mediaFolder ? (
                <p className="hint">音乐和照片的标签只用于本次建议，不会新增自动归档权限。</p>
              ) : (
                <button className="add-link" onClick={example}>
                  <Library size={16} />
                  {current.insight.bundle
                    ? `沿用「${current.insight.bundle}」这组文件的整理方式`
                    : '依据这份文件设置以后怎么归组'}
                </button>
              )}
            </>
          )}
        </>
      }
      actions={
        <div className="actions">
          <button className="secondary" onClick={close}>
            返回
          </button>
          {editable &&
            (hasChanged || (!checked && (current.directory || !canSelect(current))) ? (
              <button className="primary" onClick={check}>
                {current.directory ? '允许检查此文件夹' : '检查新去向'}
                <ArrowRight size={16} />
              </button>
            ) : (
              <button
                className="primary"
                onClick={() => {
                  close()
                  approve([submit], current.directory, after)
                }}
              >
                {current.directory ? '确认整夹移动' : '仅本次采用'}
                <Check size={16} />
              </button>
            ))}
        </div>
      }
    />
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
  const carried = scope?.startsWith('q:')
  const [filter, setFilter] = useState<Filter>((carried ? 'all' : scope || 'all') as Filter)
  const [query, setQuery] = useState(carried ? scope!.slice(2) : '')
  const intent = useMemo(() => compileQuery(query), [query])
  const [page, setPage] = useState(0)
  const [selected, select] = useState<Set<string>>(new Set())
  const [detail, show] = useState<Item | null>(null)
  const [activeGroup, setActiveGroup] = useState('')
  const list = useRef<HTMLDivElement>(null)
  const started = useRef(false)
  const indexing = s.indexing
  const isReading = indexing.phase === 'running' || indexing.phase === 'paused'
  const indexControl = async (action: 'start' | 'pause' | 'stop' | 'resume' | 'dismiss') => {
    const ok = await task('', async () => {
      await call('index_control', { action, token: scan?.token ?? '' })
      await refresh()
      return true
    })
    if (ok && (action === 'stop' || action === 'dismiss')) await reload()
  }
  const keepSelected = useRef<string[] | null>(null)
  const reload = async (limit = 0, opening = false) => {
    setActiveGroup('')
    if (!opening) {
      keepSelected.current = items.filter((i) => selected.has(i.id)).map((i) => i.identity)
    }
    if (pending) {
      await task(limit ? '正在本机识别待核对文件' : '正在更新待核对文件', async () => {
        await call('refresh_inbox', { limit })
        await refresh()
        if (opening) setPage(0)
      })
      return
    }
    await task(
      limit ? '正在进行本机识别' : '正在检查目录本层',
      async () => {
        const data = await call<Scan>('scan', { limit })
        if (
          opening &&
          s.config.autoIndex &&
          s.config.mode !== 'rules' &&
          s.config.readContent &&
          data.remaining > 0 &&
          indexing.phase === 'idle' &&
          !s.paused
        ) {
          try {
            await call('index_control', { action: 'start', token: data.token })
            await refresh()
          } catch {
            notify('未自动启动识别。可在预览中手动开始。')
          }
        }
        return data
      },
      (result) => {
        setScan(result)
        if (opening) setPage(0)
      },
    )
  }
  useEffect(() => {
    if (!started.current) {
      started.current = true
      void reload(0, true)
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
  // After a whole-list refresh (scan / refresh_inbox), only the exact same
  // unchanged files (same kernel identity and still selectable) inherit the
  // previous selection; replaced or edited files never do.
  useEffect(() => {
    const identities = keepSelected.current
    if (!identities) return
    keepSelected.current = null
    select(inheritSelection(identities, items, canSelect))
  }, [items])
  const matches = useMemo(
    () =>
      items.filter((i) => {
        if (
          filter === 'folders'
            ? !i.directory
            : filter === 'ready'
              ? !canBulkSelect(i)
              : filter === 'conflict'
                ? i.state !== 'conflict' &&
                  !(i.state === 'review' && (i.insight.conflict || i.insight.uncertain))
                : filter === 'held'
                  ? i.state !== 'held'
                  : filter !== 'all' && i.kind !== filter
        )
          return false
        return !query.trim() || intent.matchesItem(i)
      }),
    [items, filter, intent, query],
  )
  const groups = useMemo(() => {
    const buckets = new Map<string, Item[]>()
    for (const item of matches) {
      if (!canBulkSelect(item)) continue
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
  const ready = rows.filter(canBulkSelect)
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
    const max = Math.max(0, Math.ceil(rows.length / 60) - 1)
    if (page > max) setPage(max)
  }, [rows.length, page])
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
          <h1>{pending ? '待核对' : '预览已有文件'}</h1>
          <span>{rows.length.toLocaleString()} 项</span>
          <SearchBox value={query} change={setQuery} placeholder="按名称、标题或分组查找" />
          {!pending &&
            scan &&
            indexing.phase === 'idle' &&
            s.config.mode !== 'rules' &&
            s.config.readContent && (
              <ReviewTools
                key={scan.token}
                s={s}
                scan={scan}
                matches={matches}
                task={task}
                existingOnly={false}
                onConfirm={(rows) => approve(rows, false, after)}
              />
            )}
          <IconBtn icon={RefreshCw} label="重新扫描" onClick={() => reload()} size={18} />
        </div>
        {intent.archiveOnly.length > 0 && (
          <div className="search-cues">
            <FileSearch size={15} />
            <span>仅适用于整理历史，已忽略</span>
            {intent.archiveOnly.map((f) => (
              <b key={f}>{f}</b>
            ))}
          </div>
        )}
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
          {!pending && scan && (
            <ReviewTools
              key={scan.token}
              s={s}
              scan={scan}
              matches={matches}
              task={task}
              existingOnly
              onConfirm={(rows) => approve(rows, false, after)}
            />
          )}
          {s.config.mode !== 'rules' &&
            s.config.readContent &&
            !isReading &&
            (pending || (scan && scan.remaining > 0)) && (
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
        {!pending &&
          scan &&
          s.config.mode !== 'rules' &&
          s.config.readContent &&
          (scan.remaining > 0 || indexing.phase !== 'idle') && (
            <div className={'index-bar ' + indexing.phase}>
              <i
                aria-hidden="true"
                style={{ width: (indexing.total ? (100 * indexing.processed) / indexing.total : 0) + '%' }}
              />
              <ScanText size={17} />
              {isReading ? (
                <>
                  <strong>
                    {indexing.phase === 'paused' ? '已暂停' : '后台识别'} {indexing.processed} /{' '}
                    {indexing.total}
                  </strong>
                  <span>{s.paused ? '请先从圆环恢复整理' : '可返回圆环，当前预览保持不变'}</span>
                  <span className="grow" />
                  {indexing.phase === 'running' ? (
                    <button className="plain" onClick={() => indexControl('pause')}>
                      <CirclePause size={16} />
                      暂停识别
                    </button>
                  ) : (
                    <button className="plain" disabled={s.paused} onClick={() => indexControl('resume')}>
                      <CirclePlay size={16} />
                      继续识别
                    </button>
                  )}
                  <button className="plain" onClick={() => indexControl('stop')}>
                    <CircleStop size={16} />
                    停止
                  </button>
                </>
              ) : indexing.phase === 'finished' ? (
                <>
                  <strong>识别完成</strong>
                  <span>
                    已检查 {indexing.processed} 份
                    {indexing.skipped ? ' · ' + indexing.skipped + ' 份需核对或跳过' : ''}
                  </span>
                  <span className="grow" />
                  <button className="plain accent" onClick={() => indexControl('dismiss')}>
                    更新预览 <ArrowRight size={16} />
                  </button>
                </>
              ) : (
                <>
                  <strong>还有 {scan.remaining.toLocaleString()} 份可读标题</strong>
                  <span>
                    {scan.indexed > 0 ? '已检查 ' + scan.indexed + ' 份 · ' : ''}只在本机读取，不会移动文件
                  </span>
                  <span className="grow" />
                  <button
                    className="plain accent"
                    title={s.paused ? '请先恢复整理' : '可切回圆环或最小化窗口'}
                    disabled={s.paused}
                    onClick={() => indexControl('start')}
                  >
                    后台识别全部标题 <ArrowRight size={15} />
                  </button>
                </>
              )}
            </div>
          )}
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
              {groupOptions.length > 3 ? (
                <DossierBrowser options={groupOptions} pick={focusGroup} s={s} />
              ) : (
                <span>建议成组</span>
              )}
              {groupOptions.slice(0, 8).map(([key, group]) => {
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
            <Checkmark on={allOn} partial={!allOn && selected.size > 0} />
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
          customized={(previousId, p) => {
            if (pending) {
              void refresh()
            } else {
              setScan((prev) =>
                prev ? { ...prev, items: prev.items.map((i) => (i.id === previousId ? p : i)) } : prev,
              )
            }
          }}
          task={task}
          teach={teach}
          approve={approve}
          notify={notify}
        />
      )}
    </section>
  )
}
