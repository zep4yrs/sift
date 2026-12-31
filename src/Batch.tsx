import { useEffect, useMemo, useRef, useState } from 'react'
import { ChevronLeft, ChevronRight, Search, FolderOpen, CornerDownRight, Layers3, X } from 'lucide-react'
import { FileDetail } from './Detail'
import { IconBtn, KindIcon, Overlay, type Task } from './ui'
import { basename, call, dirname, readable, bytes, type Snapshot, type Item, type Entry } from './api'

export function Steps({
  total,
  page,
  size,
  move,
}: {
  total: number
  page: number
  size: number
  move: (n: number) => void
}) {
  const n = Math.ceil(total / size)
  if (n <= 1) return null
  return (
    <div className="pager">
      <IconBtn
        size={15}
        icon={ChevronLeft}
        disabled={page === 0}
        label="上一页"
        onClick={() => move(page - 1)}
      />
      {page + 1} / {n}
      <IconBtn
        size={15}
        icon={ChevronRight}
        disabled={page + 1 >= n}
        label="下一页"
        onClick={() => move(page + 1)}
      />
    </div>
  )
}

function Find({
  value,
  change,
  placeholder,
  focus = false,
}: {
  value: string
  change: (v: string) => void
  placeholder: string
  focus?: boolean
}) {
  return (
    <label className="batch-find">
      <Search size={16} />
      <input
        type="search"
        autoFocus={focus}
        placeholder={placeholder}
        value={value}
        onChange={(e) => change(e.target.value)}
      />
      {value && <IconBtn label="清空筛选" size={15} icon={X} onClick={() => change('')} />}
    </label>
  )
}

export function DossierBrowser({
  options,
  pick,
  s,
}: {
  options: [string, Item[]][]
  pick: (key: string) => void
  s: Snapshot
}) {
  const [open, setOpen] = useState(false)
  const [query, setQuery] = useState('')
  const [page, setPage] = useState(0)
  const filtered = useMemo(() => {
    const q = query.toLowerCase().trim()
    if (!q) return options
    return options.filter(([, items]) => {
      const first = items[0]
      return (
        [first.group, dirname(first.from), dirname(first.to!)].some((v) => v.toLowerCase().includes(q)) ||
        items.some((i) => i.name.toLowerCase().includes(q) || i.insight.title.toLowerCase().includes(q))
      )
    })
  }, [options, query])
  const current = Math.max(0, Math.min(page, Math.ceil(filtered.length / 24) - 1))
  return (
    <>
      <button
        className="all-dossiers"
        aria-label={'查看全部 ' + options.length + ' 组'}
        onClick={() => {
          setQuery('')
          setPage(0)
          setOpen(true)
        }}
      >
        <Layers3 size={15} />
        全部 {options.length} 组
      </button>
      {open && (
        <Overlay wide title="按组查看" close={() => setOpen(false)}>
          <div className="batch-tools">
            <Find
              focus
              value={query}
              change={(v) => {
                setQuery(v)
                setPage(0)
              }}
              placeholder="查找组名、路径或组内文件"
            />
            <span>{filtered.length} 组</span>
            <Steps total={filtered.length} page={current} size={24} move={setPage} />
          </div>
          <div className="dossier-browser" key={current + ':' + query}>
            {!filtered.length && <p>没有符合条件的资料组，试试文件名中的关键词。</p>}
            {filtered.slice(current * 24, current * 24 + 24).map(([id, items]) => {
              const a = items[0]
              const route = readable(dirname(a.from), s) + ' → ' + readable(dirname(a.to!), s)
              return (
                <button
                  key={id}
                  className="dossier"
                  onClick={() => {
                    setOpen(false)
                    pick(id)
                  }}
                >
                  <FolderOpen size={20} />
                  <div>
                    <strong>{a.group}</strong>
                    <span title={route}>{route}</span>
                    <small>
                      {items
                        .slice(0, 2)
                        .map((i) => i.name)
                        .join('、')}
                    </small>
                  </div>
                  <b>{items.length} 份</b>
                  <ChevronRight size={16} />
                </button>
              )
            })}
          </div>
          <div className="dossier-caption">
            <CornerDownRight size={15} />
            选中一组后可逐份检查，确认移动后才会归档。
          </div>
        </Overlay>
      )}
    </>
  )
}
type SummaryRow = Pick<Item, 'id' | 'directory' | 'kind' | 'size'> & {
  name: string
  from: string
  to: string
  item?: Item
}
function CommitDetail({
  item,
  s,
  task,
  close,
}: {
  item: Item
  s: Snapshot
  task?: Task
  close: () => void
}) {
  const locate = () => {
    const work = () => call('locate', { id: item.id, history: false })
    if (task) void task('', work)
    else void work().catch(() => {})
  }
  return (
    <FileDetail
      item={item}
      s={s}
      close={close}
      locate={locate}
      plan={
        <>
          <dl className="details">
            <dt>来源</dt>
            <dd>
              {readable(dirname(item.from), s)}
              {!item.directory && ' · ' + bytes(item.size)}
            </dd>
            <dt>归档去向</dt>
            <dd>{item.to ? readable(item.to, s) : '保持原位'}</dd>
            <dt>当前判断</dt>
            <dd>{item.reason}</dd>
            {item.insight.title && (
              <>
                <dt>识别标题</dt>
                <dd>{item.insight.title}</dd>
              </>
            )}
            {item.group && (
              <>
                <dt>建议分组</dt>
                <dd>{item.group}</dd>
              </>
            )}
          </dl>
          <p className="hint">确认移动前可切换到「查看内容」只读预览原件，预览不会改动文件或整理方案。</p>
        </>
      }
      actions={
        <div className="actions">
          <button className="secondary" onClick={close}>
            返回清单
          </button>
        </div>
      }
    />
  )
}
export function BatchList({
  plan,
  s,
  proceed,
  label,
  task,
}: {
  plan: { kind: 'commit'; rows: Item[] } | { kind: 'undo'; ids: string[] }
  s: Snapshot
  proceed: (disabled: boolean) => React.ReactNode
  label: string
  task?: Task
}) {
  const [page, setPage] = useState(0)
  const [query, setQuery] = useState('')
  const [detail, setDetail] = useState<Item | null>(null)
  const list = useRef<HTMLDivElement>(null)
  const rows = useMemo<SummaryRow[]>(() => {
    if (plan.kind === 'commit')
      return plan.rows.map((i) => ({
        id: i.id,
        name: i.name || basename(i.from),
        kind: i.kind,
        directory: i.directory,
        size: i.size,
        from: i.from,
        to: i.to || '',
        item: i,
      }))
    const set = new Set(plan.ids)
    return s.entries
      .filter((e) => set.has(e.id))
      .map((e: Entry) => ({
        id: e.id,
        name: basename(e.destination),
        kind: e.kind,
        directory: e.directory,
        size: e.size,
        from: e.destination,
        to: e.source,
      }))
  }, [plan, s.entries])
  const summary = useMemo(
    () => ({
      places: new Set(rows.map((r) => dirname(r.to).toLowerCase())).size,
      renames: rows.filter((r) => basename(r.from) !== basename(r.to)).length,
      amount: bytes(rows.reduce((sum, i) => sum + i.size, 0)),
    }),
    [rows],
  )
  const condition = query.trim().toLowerCase()
  const filtered = useMemo(
    () =>
      condition
        ? rows.filter(
            (r) => r.from.toLowerCase().includes(condition) || r.to.toLowerCase().includes(condition),
          )
        : rows,
    [rows, condition],
  )
  const current = Math.max(0, Math.min(page, Math.ceil(filtered.length / 30) - 1))
  useEffect(() => {
    list.current?.scrollTo(0, 0)
  }, [current, condition])
  const incomplete = plan.kind === 'undo' && rows.length !== plan.ids.length
  return (
    <>
      {rows.length > 30 && (
        <>
          <div className="batch-tools">
            <Find
              value={query}
              change={(v) => {
                setQuery(v)
                setPage(0)
              }}
              placeholder="在清单内核对原名或去向"
            />
            <Steps total={filtered.length} page={current} size={30} move={setPage} />
          </div>
          <p className="summary-facts">
            {condition
              ? '匹配 ' + filtered.length + ' / ' + rows.length + ' 项，请清空筛选后再确认全部'
              : '共 ' +
                rows.length +
                ' 项 · ' +
                summary.amount +
                ' · ' +
                summary.places +
                ' 个位置 · ' +
                summary.renames +
                ' 项改名'}
          </p>
        </>
      )}
      {incomplete && <p className="summary-facts">历史记录已改变，请返回后重新选择。</p>}
      <div className="summary-list" aria-label={label + '清单'} ref={list}>
        {filtered.slice(current * 30, current * 30 + 30).map((i) => (
          <div key={i.id}>
            <KindIcon kind={i.kind} folder={i.directory} size={20} />
            <div className="info-lines">
              <strong title={i.from}>{basename(i.from)}</strong>
              <small title={i.to}>→ {i.to ? readable(i.to, s) : '保持原位'}</small>
            </div>
            {i.item && (
              <IconBtn
                label={'查看 ' + i.name + ' 的详情'}
                icon={ChevronRight}
                size={16}
                onClick={() => setDetail(i.item ?? null)}
              />
            )}
          </div>
        ))}
        {!filtered.length && <p className="summary-facts">没有匹配项</p>}
      </div>
      {proceed(!!condition || incomplete || !rows.length)}
      {detail && (
        <CommitDetail
          key={detail.id + detail.previewVersion}
          item={detail}
          s={s}
          task={task}
          close={() => setDetail(null)}
        />
      )}
    </>
  )
}
