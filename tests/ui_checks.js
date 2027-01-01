/* Playwright evaluates this against the production DOM, never in the desktop app. */
async function checkSurface({ surface }) {
  await document.fonts.ready
  const issues = new Set()
  const visible = (node) =>
    node.checkVisibility({ opacityProperty: true, visibilityProperty: true }) &&
    node.getBoundingClientRect().width > 0 &&
    node.getBoundingClientRect().height > 0
  const root = document.querySelector('dialog[open]') || document.querySelector('.application')
  if (!root) throw Error('No application or dialog')
  const query = (selector) => [...root.querySelectorAll(selector)].filter(visible)
  const text = (el) =>
    (el.innerText || el.getAttribute('aria-label') || el.className).trim().replace(/\s+/g, ' ').slice(0, 36)
  const box = (el) => el.getBoundingClientRect()
  // Hover icons, the brand's italic overhang and the status LED draw outside their
  // layout boxes. Overflow only hides content when the element actually clips it.
  const clipped = (el) => {
    const style = getComputedStyle(el)
    return (
      (style.overflowX !== 'visible' && el.scrollWidth > el.clientWidth + 1) ||
      (style.overflowY !== 'visible' && el.scrollHeight > el.clientHeight + 1)
    )
  }
  const outside = (r) =>
    r.left < -0.5 || r.top < -0.5 || r.right > innerWidth + 0.5 || r.bottom > innerHeight + 0.5
  const covered = (el) => {
    const r = box(el)
    return !el.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2))
  }
  const fail = (code, el) => issues.add(code + (el ? ' · ' + text(el) : ''))
  const styles = getComputedStyle(document.documentElement)
  if (
    styles.backgroundColor !== 'rgb(255, 255, 255)' ||
    styles.getPropertyValue('--blue').trim().toLowerCase() !== '#174bff'
  )
    fail('基础色偏离白底与系统蓝')
  if (!styles.fontFamily.includes('Outfit') || !document.fonts.check('15px "Outfit Variable"'))
    fail('主字体未加载')
  if (
    document.documentElement.scrollWidth > innerWidth + 1 ||
    document.documentElement.scrollHeight > innerHeight + 1
  )
    fail('窗口出现整体滚动')
  if (root.matches('dialog') && outside(box(root))) fail('弹窗溢出窗口')
  const fixed = [
    '.titlebar button',
    '.files-title button',
    '.bottom-actions button',
    '.filterbar > button',
    '.hub button',
    '.home-foot button',
    '.coach-bubble button',
    '.activity-zone button',
    'button.preview-existing',
    '.actions button',
    '.primary',
    '.setup-leave',
    '.detail-title button',
  ]
  for (const el of query(fixed.join(','))) {
    const r = box(el)
    if (outside(r)) fail('控件超出窗口', el)
    if (!el.disabled && covered(el)) fail('控件被遮挡', el)
    if (clipped(el)) fail('按钮文字被截断', el)
    const minimum = el.matches('.icon-btn') ? 29 : 18
    if (Math.min(r.width, r.height) < minimum) fail('控件点击区过小', el)
    if (el.matches('.primary') && !el.matches(':hover,:active')) {
      const style = getComputedStyle(el)
      if (style.backgroundColor !== 'rgb(18, 19, 23)' || style.color !== 'rgb(255, 255, 255)')
        fail('主操作样式不一致', el)
    }
  }
  for (const el of query(
    '.receipt-status, .file-line .state, .files-title h1, .coach-bubble [role=status], .detail-tabs button',
  )) {
    if (clipped(el)) fail('关键状态或标题被截断', el)
  }
  if (query('button.primary:not(:disabled)').length > 1) fail('同一操作层有多个主按钮')
  if (surface === 'home') {
    if (query('.activity-zone > .receipt').length !== 1 || query('.activity-zone > *').length !== 1)
      fail('环下必须只有一条回执')
    if (query('.home-coach').length > 1) fail('引导只能指向一个目标')
    if (
      query('.home-foot .auto-scope, .guide-card, .scope-chip, .auto-scope-btn').length ||
      query('.home-foot, .activity-zone > :not(.receipt)').some((el) =>
        /自动整理范围|查看自动程度和适用范围/.test(el.innerText),
      )
    )
      fail('首页重复展示整理范围或独立教学卡')
    const receipt = query('.activity-zone > .receipt')[0]
    if (receipt && query('.activity-zone .auto-action.accent').length > 1) fail('回执出现多个主操作')
    for (const el of query('.receipt-name,.receipt-path')) {
      // Count text lines, not button padding or the height of a neighbouring icon.
      const range = document.createRange()
      const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT)
      const lines = []
      while (walker.nextNode()) {
        const node = walker.currentNode
        if (!node.textContent.trim()) continue
        range.selectNodeContents(node)
        lines.push(...Array.from(range.getClientRects(), (r) => r.top + r.height / 2))
      }
      if (
        lines.length &&
        Math.max(...lines) - Math.min(...lines) > parseFloat(getComputedStyle(el).fontSize) * 0.8
      )
        fail('回执单行内容换行', el)
    }
  }
  return [...issues]
}
