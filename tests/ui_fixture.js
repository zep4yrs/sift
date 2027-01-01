// Only Playwright injects this bridge. The application and its production bundle stay untouched.
;(() => {
  const scene = new URL(location.href).searchParams.get('scene')
  const kinds = ['document', 'image', 'video', 'software', 'music', 'other']
  const places = ['下载', '文档', '图片', '视频', '桌面', '音乐'].map((name) => ({
    name,
    path: 'X:\\合成样本\\' + name,
    available: true,
  }))
  const source = places[0].path
  const target = places[1].path
  const name = '项目验收材料与会议纪要_内部修订版_请复核原件和最终归档去向_2026年12月.txt'
  const active = scene !== 'welcome'
  const waiting = scene === 'waiting' || scene === 'reduced'
  const paused = scene === 'paused' || scene === 'interrupted'
  const canMove = scene !== 'suggest'
  const legacy = scene === 'files'
  const ring = ['ring', 'ring-system', 'ring-setting'].includes(scene)
  const history = ring || ['history', 'interrupted', 'locations'].includes(scene)
  const config = {
    sources: [source],
    routes: kinds.map((kind, i) => ({
      kind,
      root: places[(i + 1) % places.length].path,
      folder: '来自下载',
      enabled: true,
      auto: canMove && i === 0,
    })),
    topics: [],
    excluded: [],
    mode: 'smart',
    readContent: true,
    useHistory: false,
    keepIndex: false,
    autoIndex: false,
    mediaTags: false,
    reportStyle: 'adaptive',
    smartNames: false,
    graceSecs: 300,
    tray: false,
    reduceMotion: scene === 'ring-setting',
  }
  const item = {
    existing: legacy,
    id: 'original',
    name,
    from: source + '\\' + name,
    to: target + '\\来自下载\\' + name,
    kind: 'document',
    reason: waiting ? '等待复查' : '按文件类型归档',
    group: '',
    scope: '',
    state: waiting ? 'waiting' : 'ready',
    size: 1024,
    directory: false,
    automatic: waiting,
    remaining: waiting ? 299 : 0,
    previewVersion: 'v1',
    identity: 'original-v1',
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
  }
  const entries = history
    ? [1, 2, 3].map((i) => ({
        id: 'entry-' + i,
        batch: 'example',
        source: source + '\\记录' + i + '.txt',
        destination: target + '\\来自下载\\记录' + i + '.txt',
        kind: 'document',
        reason: '按类型归档',
        group: '',
        time: 1700000000000 - i,
        automatic: false,
        note: '',
        directory: false,
        size: 42,
        status: scene === 'interrupted' && i === 1 ? 'conflict' : i === 3 ? 'undone' : 'moved',
        reverted: i === 3 ? 1700000100000 : null,
        ...(scene === 'history' && i < 3
          ? {
              undoError: '原名被占用，两份文件都已保留',
              undoCause: 'occupied',
              undoFailedAt: 1700000200000,
            }
          : {}),
      }))
    : []
  if (ring) {
    const names = ['会议纪要.txt', '日落.jpg', '样片.mp4', '工具.zip', '录音.wav', '素材.dat']
    const sample = entries[0]
    entries.length = 0
    kinds.forEach((kind, i) => {
      entries.push({
        ...sample,
        id: 'ring-' + kind,
        time: sample.time - i * 1000,
        kind,
        source: source + '\\' + names[i],
        destination: config.routes[i].root + '\\来自下载\\' + names[i],
      })
    })
  }
  if (scene === 'locations') {
    entries[0].automatic = true
    entries[2].destination = target + '\\来自下载\\归档后新名.txt'
    for (const [index, status] of ['conflict', 'restoring', 'prepared'].entries()) {
      const filename = '核对' + (index + 1) + '.txt'
      entries.push({
        ...entries[1],
        id: status,
        status,
        source: source + '\\' + filename,
        destination: target + '\\来自下载\\' + filename,
      })
    }
  }
  const halt = paused
    ? {
        kind: scene === 'interrupted' ? 'interrupted' : 'paused',
        reason: scene === 'interrupted' ? '有中断的操作仍需复核' : '自动整理已暂停',
      }
    : null
  const action = (id, label) => ({ id, label })
  const focus = {
    kind: paused ? 'stopped' : waiting ? 'waiting' : !canMove ? 'scope' : legacy ? 'legacy' : 'idle',
    title: waiting ? '还需等 299 秒' : halt?.reason || '已准备好接收新文件',
    detail: halt?.reason || '',
    remaining: item.remaining,
    itemId: waiting ? item.id : null,
    actions: [
      scene === 'interrupted'
        ? action('conflicts', '核对记录')
        : paused
          ? action('resume', '恢复整理')
          : waiting
            ? action('progress', '查看进度')
            : action('view_scope', '查看自动程度和适用范围'),
    ],
  }
  const scope = {
    mode: config.mode,
    modeName: '尽量自动',
    autoAllowed: canMove,
    graceSecs: config.graceSecs,
    summary: canMove ? '尽量自动 · 自动移动：文档 · 等待 5 分钟' : '只生成建议',
    sources: [{ path: source, name: '下载', watching: !paused, available: true, reason: '' }],
    autoKinds: canMove ? ['document'] : [],
    suggestKinds: canMove ? kinds.slice(1) : kinds,
    topics: [],
    conditions: [],
  }
  const guide = {
    version: 1,
    status: 'not_started',
    dismissed: history,
    skipped: false,
    completed: false,
    legacy: false,
    located: false,
    searched: false,
    step: !active ? 'welcome' : history ? 'yield' : legacy ? 'preview_old' : 'empty_inbox',
    title: legacy ? '预览已有文件' : '没有旧文件，准备好接收新下载',
    detail: '没有旧文件需要预览。',
    actions: [],
    entryId: null,
    oldName: '',
    newName: '',
    place: '',
    restoredPlace: '',
    destination: '',
    source: '',
  }
  const state = {
    build: { version: '1.0.0', edition: 'standard', debug: true, arch: 'x86_64', revision: '123456789abc' },
    indexing: { phase: 'idle', processed: 0, total: 0, skipped: 0, saved: 0 },
    config,
    places,
    active,
    paused,
    guide,
    draft: null,
    lab: false,
    ocr: [],
    vision: false,
    semantic: false,
    paddle: false,
    semanticError: null,
    entries,
    inbox: waiting ? [item] : [],
    notices: [],
    protectedDirs: 0,
    oldFiles: legacy ? 1 : 0,
    activated: active ? 1700000000000 : 0,
    revision: 1,
    waiting: waiting ? 1 : 0,
    sampleReady: false,
    autoStart: false,
    autoSort: active
      ? {
          caption:
            scene === 'interrupted'
              ? '待复核'
              : paused
                ? '已暂停'
                : waiting
                  ? '正在观察'
                  : canMove
                    ? '自动整理中'
                    : '只生成建议',
          scope,
          halt,
          focus,
          last: null,
          legacyFiles: legacy ? 1 : 0,
          items: waiting
            ? [{ ...item, stage: 'waiting', condition: 'waiting_download', actions: focus.actions }]
            : [],
        }
      : null,
  }
  const calls = []
  const unexpected = []
  const probe = { calls, unexpected, copied: [], denyClipboard: false }
  window.siftProbe = probe
  Object.defineProperty(navigator, 'clipboard', {
    value: {
      async writeText(value) {
        if (probe.denyClipboard) throw new DOMException('Test clipboard blocked', 'NotAllowedError')
        probe.copied.push(value)
      },
    },
  })
  window.isTauri = true
  let sequence = 0
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: 'main' } },
    transformCallback: () => ++sequence,
    unregisterCallback: () => {},
    invoke: async (command, args) => {
      if (command === 'plugin:event|listen') return ++sequence
      if (command === 'plugin:event|unlisten') return
      const req = args?.req
      if (command === 'request' && req) {
        calls.push(structuredClone(req))
        switch (req.op) {
          case 'state':
            return structuredClone(state)
          case 'save_draft':
            return
          case 'discover':
            return []
          case 'refresh_inbox':
            return
          case 'recheck': {
            const entry = entries.find((e) => e.id === req.id)
            if (scene !== 'locations' || !entry || entry.status !== 'restoring') break
            entry.status = 'undone'
            entry.reverted = 1700000200000
            state.revision++
            return structuredClone(entry)
          }
          case 'scan':
            return {
              remaining: 0,
              indexed: 0,
              items: legacy ? [item] : [],
              total: legacy ? 1 : 0,
              folders: 0,
              ignored: 0,
              warnings: [],
              token: 'test-scan',
            }
          case 'preview':
            return {
              kind: 'text',
              text: '合成样本正文，仅用于界面检查。',
              encoding: 'UTF-8',
              truncated: false,
            }
          case 'release_preview':
            return
          case 'enter_lab':
            state.active = true
            state.lab = true
            state.sampleReady = true
            state.guide.step = 'lab_download'
            return
        }
      }
      unexpected.push(req?.op || command)
      throw new Error('Unexpected call in the UI test: ' + (req?.op || command))
    },
  }
})()
