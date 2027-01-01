import { test } from 'node:test'
import { homeActivity, waitLabel } from '../src/homeStatus.ts'
import { buildLabel } from '../src/buildInfo.ts'
import assert from 'node:assert/strict'
import {
  compileQuery,
  historyView,
  needsRecheck,
  collections,
  collectionKey,
  editionKey,
  relatedVersions,
  reviewSummary,
} from '../src/library.ts'
import { inheritSelection, previewBlockedReason, previewCaption, previewDataUrl } from '../src/preview.ts'
const when = new Date(2026, 0, 2, 15, 32)
const stamp = (y, m, d, h = 4) => new Date(y, m - 1, d, h, 0, 0).getTime()
const sample = (name, fields = {}) => ({
  source: 'D:\\下载\\' + name,
  destination: 'D:\\归档\\' + name,
  id: name,
  status: 'moved',
  group: '',
  reason: '',
  note: '',
  kind: 'document',
  automatic: false,
  time: when.getTime(),
  ...fields,
})
const corpus = [
  sample('004.pdf', { destination: 'D:\\资料\\线性代数期末模拟试卷_D卷.pdf', automatic: true }),
  sample('线性代数期末试卷_答案.pdf'),
  sample('007.pdf', { time: stamp(2025, 12, 31), heading: '人工智能在教育中的应用研究论文', tone: '蓝色' }),
  sample('人工智能论文.pdf', { time: stamp(2025, 11, 30), tone: '蓝色' }),
  sample('carryover(1).zip', { kind: 'software', group: '压缩包' }),
  sample('工具.exe', { kind: 'software' }),
  sample('资料.zip.pdf'),
  sample('预览.png', { kind: 'image', status: 'undone', reverted: stamp(2026, 1, 2) }),
  sample('前端预算.xlsx', { time: stamp(2026, 1, 1) }),
  sample('Filing_2025.PDF', { time: stamp(2025, 12, 1, 0) }),
]
const hits = (q) => corpus.filter(compileQuery(q, when).matches).map((e) => e.id)
test('feedback includes only the app build, independent of optional model state or private paths', () => {
  const info = {
    version: '1.1.2',
    edition: 'lite',
    debug: false,
    arch: 'x86_64',
    revision: null,
    source: 'X:\\合成样本\\隐私.txt',
    log: 'not for feedback',
  }
  assert.deepEqual(buildLabel(info), {
    label: 'v1.1.2 · Lite',
    text: '拾序 · Sift v1.1.2 · Lite · Windows x64 · 发布构建 · 无提交信息',
  })
  assert.equal(buildLabel({ ...info, revision: info.source }).text, buildLabel(info).text)
  assert.equal(
    buildLabel({ ...info, debug: true, edition: 'custom', arch: 'aarch64', revision: '123456789abc' }).text,
    '拾序 · Sift v1.1.2 · 自定义版 · Windows ARM64 · 调试构建 · 源码基线 123456789abc',
  )
})
test('old and new names, relative calendar, natural language, exclusion', () => {
  assert.deepEqual(hits('帮我找一下今天归档的线性代数试卷，不要答案'), ['004.pdf'])
  assert.deepEqual(hits('004.pdf'), ['004.pdf'])
  assert.deepEqual(hits('D卷'), ['004.pdf'])
  assert.deepEqual(hits('今天自动整理的 PDF'), ['004.pdf'])
  assert.deepEqual(hits('上个月下载的关于人工智能的论文，封面是蓝色的'), ['007.pdf'])
  assert.deepEqual(hits('昨天的表格'), ['前端预算.xlsx'])
  assert.deepEqual(hits('本周的表格'), ['前端预算.xlsx'])
  assert.deepEqual(hits('2025年12月的PDF'), ['007.pdf', 'Filing_2025.PDF'])
  assert.deepEqual(hits('今天的压缩包'), ['carryover(1).zip'])
  assert.deepEqual(hits('已撤销的图片'), ['预览.png'])
  assert.deepEqual(hits('"资料.zip"'), ['资料.zip.pdf'])
  assert.deepEqual(hits('去年 PDF -论文'), ['Filing_2025.PDF'])
})
test('project groups cross destinations but not sources, with an exact history filter', () => {
  const first = sample('星河_报告.pdf', { project: '星河科技' })
  const second = sample('现场.png', { project: '星河科技', destination: 'D:\\照片\\现场.png', kind: 'image' })
  const other = sample('星河_产品.pdf', { project: '星河科技', source: 'D:\\桌面\\星河_产品.pdf' })
  const done = collections([
    first,
    second,
    other,
    sample('星河_退回.txt', { project: '星河科技', status: 'undone' }),
  ])
  assert.equal(done.length, 2)
  assert.equal(done[0].entries.length, 2)
  assert.equal(done[0].folders.length, 2)
  assert.equal(collectionKey(first), collectionKey(second))
  assert.notEqual(collectionKey(first), collectionKey(other))
})
test('copy and revision relationships are advisory, source, year, and format stay distinct', () => {
  const entries = [
    '星河科技_2025_年度报告.pdf',
    '星河科技_2025_年度报告_修订版.pdf',
    '星河科技_2025_年度报告 (2).pdf',
    '星河科技_2024_年度报告.pdf',
    '星河科技_2025_年度报告_摘要.pdf',
    '星河科技_2025_年度报告.xlsx',
  ].map((n) => sample(n))
  assert.deepEqual(
    relatedVersions(entries, entries[0]).map((r) => r.id),
    [entries[1].id, entries[2].id],
  )
  assert.notEqual(editionKey(entries[0]), editionKey(entries[4]))
  assert.notEqual(editionKey(entries[0]), editionKey({ ...entries[0], source: 'D:\\桌面\\年报.pdf' }))
  assert.deepEqual(relatedVersions([sample('004.pdf'), sample('004(1).pdf')], sample('004.pdf')), [])
})
test('one decision per eligible group, protected and individually doubtful files remain separate', () => {
  const ok = {
    name: 'xx.pdf',
    state: 'review',
    from: 'D:\\下载\\xx.pdf',
    to: 'D:\\文档\\xx.pdf',
    group: '星河科技',
    insight: {},
  }
  const counts = reviewSummary([
    ok,
    ok,
    { ...ok, insight: { uncertain: true } },
    { ...ok, state: 'conflict' },
    { ...ok, state: 'waiting' },
    { ...ok, state: 'held' },
    { ...ok, state: 'protected' },
  ])
  assert.deepEqual(counts, { files: 4, decisions: 3, groups: 1 })
})

test('explicit source and destination, file size, month and alternative subjects', () => {
  const rows = [
    sample('004.pdf', {
      source: 'D:\\Desktop\\004.pdf',
      destination: 'D:\\Documents\\发票\\报销.pdf',
      size: 11 * 1024 ** 2,
      time: stamp(2025, 12, 27),
    }),
    sample('alpha.pdf', {
      source: 'D:\\桌面\\alpha.pdf',
      destination: 'D:\\文档\\合同\\采购协议.pdf',
      size: 6 * 1024 ** 2,
      time: stamp(2025, 12, 25),
    }),
    sample('abc.pdf', {
      destination: 'D:\\文档\\桌面备份\\年报.pdf',
      size: 14 * 1024 ** 2,
      time: stamp(2025, 12, 25),
    }),
    sample('abc_doc.pdf', {
      source: 'D:\\桌面\\abc_doc.pdf',
      destination: 'D:\\图片\\合同.pdf',
      size: 4 * 1024 ** 2,
    }),
  ]
  const find = (q) => rows.filter(compileQuery(q, when).matches).map((e) => e.id)
  assert.deepEqual(find('上周从桌面归档到文档的 PDF'), ['004.pdf', 'alpha.pdf'])
  assert.deepEqual(find('从桌面来的大于 10 MB 的 PDF'), ['004.pdf'])
  assert.deepEqual(find('上个月的发票或合同'), ['004.pdf', 'alpha.pdf'])
  assert.deepEqual(find('小于等于 6MB 的合同'), ['alpha.pdf', 'abc_doc.pdf'])
  assert.deepEqual(find('从下载归档到文档的年报'), ['abc.pdf'])
  assert.deepEqual(find('文件名包含 004.pdf'), ['004.pdf'])
})
test('unarchived search carries over title, kind, size and exclusions but reports unavailable archive-time filters', () => {
  const files = ['004.pdf', '005.pdf', '006.txt'].map((name, index) => ({
    name,
    from: 'D:\\下载\\' + name,
    to: null,
    kind: 'document',
    directory: false,
    group: '财务',
    reason: '',
    size: 32768,
    insight: { title: index === 1 ? '合同草稿' : '正式协议', tone: '蓝色' },
  }))
  const q = compileQuery('上月自动归档的蓝色封面合同 PDF，不要草稿', when)
  assert.deepEqual(
    files.filter(q.matchesItem).map((i) => i.name),
    ['004.pdf'],
  )
  assert.deepEqual(q.archiveOnly, ['上月归档', '自动归档'])
  assert.deepEqual(
    files.filter(compileQuery('004.pdf', when).matchesItem).map((i) => i.name),
    ['004.pdf'],
  )
  assert.deepEqual(files.filter(compileQuery('大于1MB', when).matchesItem), [])
})
test('undo failure stays archived and is searchable without breaking status filters', () => {
  const rows = [
    sample('失败.txt', { undoError: '原名被占用，两份文件都已保留', undoFailedAt: when.getTime() }),
    sample('正常.txt'),
    sample('已退回.txt', { status: 'undone', reverted: stamp(2026, 1, 2) }),
  ]
  const find = (q) => rows.filter(compileQuery(q, when).matches).map((e) => e.id)
  assert.deepEqual(find('已归档'), ['失败.txt', '正常.txt'])
  assert.deepEqual(find('撤销未完成'), ['失败.txt'])
  assert.deepEqual(find('已撤销'), ['已退回.txt'])
  assert.deepEqual(find('今天归档的撤销未完成'), ['失败.txt'])
})
test('review search includes every interruption and incomplete undo, without completed items', () => {
  const records = [
    ...['conflict', 'prepared', 'restoring', 'undone', 'moved'].map((status) =>
      sample(status + '.txt', { status }),
    ),
    sample('failed.txt', { undoError: '原名被占用' }),
  ]
  const find = (query) => records.filter(compileQuery(query, when).matches).map((e) => e.id)
  assert.deepEqual(find('需复核'), ['conflict.txt', 'prepared.txt', 'restoring.txt', 'failed.txt'])
  assert.deepEqual(find('撤销未完成'), ['failed.txt'])
  assert.deepEqual(find('已归档'), ['moved.txt', 'failed.txt'])
})
test('history keeps renamed files and actions on the correct side of a move', () => {
  const entry = sample('004.pdf', { destination: 'D:\\文档\\期末试卷.pdf', automatic: true })
  const moved = historyView(entry)
  assert.equal(moved.name, '期末试卷.pdf')
  assert.equal(moved.secondary, '原名 004.pdf')
  assert.equal(moved.location, entry.destination)
  assert.equal(moved.label, '自动归档')
  const undone = historyView({ ...entry, status: 'undone', reverted: 12345, undoError: 'old error' })
  assert.equal(undone.name, '004.pdf')
  assert.equal(undone.secondary, '归档名 期末试卷.pdf')
  assert.equal(undone.location, entry.source)
  assert.equal(undone.label, '已撤销')
  assert.equal(undone.time, 12345)
  const failure = historyView({ ...entry, undoError: '原名被占用', undoFailedAt: 67890 })
  assert.equal(failure.time, 67890)
  assert.match(failure.description, /原名被占用/)
  for (const status of ['conflict', 'restoring', 'prepared', 'unknown']) {
    const pending = { ...entry, status }
    assert.equal(historyView(pending).location, null)
    assert.equal(needsRecheck(pending), status !== 'unknown')
  }
})
test('quoted literals and unseparated file names keep their full text', () => {
  assert.deepEqual(hits('“004.pdf”'), ['004.pdf'])
  assert.deepEqual(hits('carryover(1).zip'), ['carryover(1).zip'])
  assert.deepEqual(hits('上个月的pdf，不要论文'), ['Filing_2025.PDF'])
})

const previewItem = (name, fields = {}) => ({
  id: 'id-' + name,
  name,
  from: 'D:\\下载\\' + name,
  to: 'D:\\文档\\' + name,
  kind: 'document',
  directory: false,
  reason: '',
  group: '',
  state: 'ready',
  size: 100,
  scope: '存量',
  automatic: false,
  remaining: 0,
  previewVersion: 'rev:1:obj',
  identity: 'ident-' + name,
  insight: {
    title: '',
    origin: '',
    topic: '',
    evidence: '',
    bundle: '',
    suggestion: '',
    conflict: false,
    uncertain: false,
  },
  ...fields,
})
const previewSnap = (config = {}) => ({
  config: { mode: 'smart', readContent: true, ...config },
})
test('preview stays collapsed behind explicit permission, format and state gates', () => {
  const item = previewItem('笔记.txt')
  assert.equal(previewBlockedReason(item, previewSnap()), '')
  assert.match(previewBlockedReason(item, previewSnap({ readContent: false })), /内容读取已关闭/)
  assert.match(previewBlockedReason(item, previewSnap({ mode: 'rules' })), /规则自动模式/)
  assert.match(previewBlockedReason(previewItem('说明.docx'), previewSnap()), /暂不支持预览此格式/)
  assert.match(previewBlockedReason(previewItem('照片.webp'), previewSnap()), /暂不支持预览此格式/)
  assert.match(previewBlockedReason(previewItem('照片.heic'), previewSnap()), /暂不支持预览此格式/)
  assert.match(
    previewBlockedReason(previewItem('旅行.jpg', { state: 'protected', reason: '受保护' }), previewSnap()),
    /受保护对象/,
  )
  assert.match(previewBlockedReason(previewItem('下载中.pdf', { state: 'waiting' }), previewSnap()), /写入中/)
  assert.match(previewBlockedReason(previewItem('文件夹', { directory: true }), previewSnap()), /文件夹/)
  assert.match(
    previewBlockedReason(previewItem('笔记.txt', { previewVersion: '' }), previewSnap()),
    /清单已更新/,
  )
})
test('preview captions describe text truncation, PDF first page and thumbnail side', () => {
  assert.equal(previewCaption({ kind: 'text', encoding: 'UTF-8' }), '文本 · UTF-8 · 已显示全文')
  assert.equal(
    previewCaption({ kind: 'text', encoding: 'GBK', truncated: true, limit: 32768 }),
    '文本 · GBK · 只显示开头 32 KiB',
  )
  assert.equal(
    previewCaption({ kind: 'pdf', width: 400, height: 533, pages: 2 }),
    'PDF 首页 · 400 × 533 · 共 2 页',
  )
  assert.equal(previewCaption({ kind: 'image', width: 1280, height: 720 }), '图片缩略图 · 1280 × 720')
  assert.equal(
    previewDataUrl({ kind: 'image', mime: 'image/png', data: 'AAAA' }),
    'data:image/png;base64,AAAA',
  )
  assert.equal(previewDataUrl({ kind: 'pdf', mime: 'text/html', data: 'AAAA' }), 'data:image/png;base64,AAAA')
  assert.equal(previewDataUrl({ kind: 'text', text: 'no image' }), '')
})

test('selection inheritance requires the same kernel identity and still-selectable file', () => {
  const selectable = (i) => ['ready', 'review', 'held'].includes(i.state)
  const before = [
    previewItem('unchanged.txt', { identity: 'same-identity' }),
    previewItem('replaced.txt', { identity: 'old-replaced' }),
    previewItem('edited.txt', { identity: 'old-edited' }),
    previewItem('protected.jpg', { identity: 'same-protected', state: 'protected' }),
  ]
  const after = [
    previewItem('unchanged.txt', { id: 'new-unchanged', identity: 'same-identity' }),
    previewItem('replaced.txt', { id: 'new-replaced', identity: 'new-replaced' }),
    previewItem('edited.txt', { id: 'new-edited', identity: 'new-edited' }),
    previewItem('protected.jpg', { id: 'new-protected', identity: 'same-protected', state: 'protected' }),
  ]
  const next = inheritSelection(
    before.map((i) => i.identity),
    after,
    selectable,
  )
  assert.deepEqual([...next], ['new-unchanged'])
  assert.equal(inheritSelection([], after, selectable).size, 0)
  assert.equal(inheritSelection(['', 'missing'], after, selectable).size, 0)
})

test('one home activity yields to real work and still surfaces failed undo after skipping', () => {
  const snapshot = {
    active: true,
    lab: false,
    paused: false,
    notices: [],
    indexing: { phase: 'idle' },
    guide: { step: 'empty_inbox', dismissed: false },
    autoSort: { items: [], focus: { kind: 'idle' } },
  }
  const owner = (fields) => homeActivity({ ...snapshot, ...fields })
  assert.equal(owner({ active: false }), 'example')
  assert.equal(owner({}), 'guide')
  assert.equal(owner({ indexing: { phase: 'running' } }), 'index')
  for (const kind of ['waiting', 'writing', 'checking', 'blocked', 'conflict', 'scope']) {
    assert.equal(owner({ autoSort: { items: [], focus: { kind } } }), 'automatic', kind)
  }
  const conflict = { step: 'conflict', dismissed: true }
  assert.equal(owner({ guide: conflict }), 'recovery')
  assert.equal(owner({ guide: conflict, paused: true }), 'automatic')
  assert.equal(owner({ notices: ['source unavailable'] }), 'automatic')
  const lab = {
    lab: true,
    guide: { step: 'lab_download', dismissed: false },
    autoSort: { items: [{ stage: 'suggested' }], focus: { kind: 'blocked' } },
  }
  assert.equal(owner(lab), 'guide')
  assert.equal(owner({ ...lab, guide: { step: 'archived', dismissed: false } }), 'automatic')
  assert.equal(owner({ ...lab, paused: true }), 'automatic')
  assert.equal(waitLabel(300), '5 分钟')
  assert.equal(waitLabel(90), '90 秒')
})
