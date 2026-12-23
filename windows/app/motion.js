// Springs, liquid glass and animated lists: the desktop side of Glass.kt

const calm = matchMedia('(prefers-reduced-motion: reduce)')

/** A Compose style spring (damping ratio, stiffness) as a CSS easing. */
function spring(ratio, stiffness) {
  const w = Math.sqrt(stiffness), damped = w * Math.sqrt(1 - ratio * ratio)
  const seconds = Math.log(400) / (ratio * w)
  const at = t => 1 - Math.exp(-ratio * w * t) * (Math.cos(damped * t) + ratio * w / damped * Math.sin(damped * t))
  const points = Array.from({ length: 41 }, (_, i) => i === 40 ? 1 : at(i / 40 * seconds).toFixed(4))
  return { duration: Math.round(seconds * 1000), easing: `linear(${points.join(',')})` }
}
const SPRINGS = {
  press: spring(.45, 400), art: spring(.55, 200), slide: spring(.85, 300), pop: spring(.5, 400),
  slow: spring(.7, 350), fast: spring(.7, 600), move: spring(.8, 400), line: spring(.55, 220)
}
for (const [name, s] of Object.entries(SPRINGS))
  document.documentElement.style.setProperty(`--${name}`, `${s.duration}ms ${s.easing}`)

/** Plays once; with reduced motion only the fade is kept. */
function motion(node, frames, options) {
  if (calm.matches) {
    if (!frames.some(f => 'opacity' in f)) return null
    frames = frames.map(f => ({ opacity: f.opacity ?? 1 }))
    options = { duration: 150, fill: options.fill || 'none' }
  }
  return node.animate(frames, options)
}

/**
 * Keeps a list of nodes in step with items: rows that stay glide to their new place,
 * new ones fade in and old ones fade out. A new scene starts over with a cascade.
 */
function sync(box, items, scene, { key, make, update }) {
  const fresh = box.scene !== scene
  let old = box.rows || new Map()
  if (fresh) { box.replaceChildren(); old = new Map() }
  const before = new Map([...old.values()].map(node => [node, node.offsetTop]))
  const rows = new Map(), seen = {}
  items.forEach((item, i) => {
    const id = key(item)
    seen[id] = (seen[id] || 0) + 1
    const name = `${id}#${seen[id]}`
    const node = old.get(name) || make()
    node.item = item; node.index = i
    update(node, item, i, !old.has(name))
    rows.set(name, node)
  })
  for (const [name, node] of old) if (!rows.has(name)) {
    Object.assign(node.style, { position: 'absolute', top: `${before.get(node)}px`, left: 0, right: 0, pointerEvents: 'none' })
    box.append(node)
    const leave = motion(node, [{ opacity: 1 }, { opacity: 0, transform: 'scale(.94)' }], { duration: 180, easing: 'ease-out', fill: 'forwards' })
    leave.onfinish = () => node.remove()
  }
  let next = box.firstChild
  for (const node of rows.values()) {
    if (node === next) next = next.nextSibling
    else box.insertBefore(node, next)
    if (node.fill && !before.has(node)) nearby(box).observe(node)
  }
  box.rows = rows; box.scene = scene

  let i = 0
  for (const node of rows.values()) {
    const was = before.get(node)
    if (was === undefined) {
      if (fresh && i > 16) break
      motion(node, [{ opacity: 0, transform: fresh ? 'translateY(22px) scale(.97)' : 'scale(.9)' }, { opacity: 1, transform: 'none' }],
        { ...SPRINGS.slide, delay: fresh ? i * 28 : 60, fill: 'backwards' })
    } else if (was !== node.offsetTop) {
      const shift = was - node.offsetTop, top = node.getBoundingClientRect().top
      const visible = y => y > -100 && y < innerHeight + 100
      if (visible(top) || visible(top + shift))
        motion(node, [{ transform: `translateY(${shift}px)` }, { transform: 'none' }], SPRINGS.move)
    }
    i++
  }
}

/** Crossfades a cover once the new picture has loaded. */
function swap(box, url = '') {
  if (box.url === url) return
  box.url = url
  const show = image => {
    if (box.url !== url) return
    const last = [...box.querySelectorAll('.layer')]
    if (image) {
      image.className = 'layer'
      box.prepend(...last, image)
      motion(image, [{ opacity: 0, transform: 'scale(.9)' }, { opacity: 1, transform: 'none' }], { duration: 350, easing: 'ease-out' })
    }
    for (const node of last) {
      const fade = motion(node, [{ opacity: 1 }, { opacity: 0 }], { duration: 350, fill: 'forwards' })
      fade.onfinish = () => node.remove()
    }
  }
  if (!url) return show(null)
  const image = Object.assign(new Image(), { alt: '', draggable: false })
  image.onload = () => show(image)
  image.onerror = () => show(null)
  image.src = url
}

/**
 * The drifting orbs and the blurred cover, painted into one tiny canvas that is stretched over the window.
 * Every repaint makes the glass above it blur again, so it moves in 10 small steps a second
 * and rests while the window is in the background. The equalizer bars share the same clock.
 */
const aurora = (() => {
  const canvas = document.getElementById('aurora')
  const pen = canvas.getContext('2d', { alpha: false, willReadFrequently: true })
  // Start and travel in % of the window width (x, y) and height (down), then the usual and the festive colour
  const orbs = [
    { x: 10, y: 0, down: 0, dx: 34, dy: 0, from: [107, 76, 230, .55], to: [209, 31, 58, .6] },
    { x: 90, y: 40, down: 0, dx: -26, dy: 6, from: [31, 162, 201, .47], to: [18, 138, 74, .55] },
    { x: 20, y: 15, down: 100, dx: 42, dy: 0, from: [208, 69, 122, .35], to: [224, 160, 48, .4] }
  ]
  let covers = [], url = '', clock = 0, last = 0, timer = 0, festive = 0, wanted = 0, beat = 0
  const towards = (now, goal, step) => now < goal ? Math.min(goal, now + step) : Math.max(goal, now - step)

  function paint() {
    const w = canvas.width, h = canvas.height, t = (1 - Math.cos(Math.PI * clock / 14)) / 2
    pen.globalAlpha = 1
    pen.fillStyle = '#070A14'
    pen.fillRect(0, 0, w, h)
    for (const o of orbs) {
      const x = (o.x + o.dx * t) * w / 100, y = o.y * w / 100 + (o.down + o.dy * t) * h / 100
      const [r, g, b, a] = o.from.map((c, i) => c + (o.to[i] - c) * festive)
      const glow = pen.createRadialGradient(x, y, 0, x, y, w * .45)
      glow.addColorStop(0, `rgba(${r},${g},${b},${a})`)
      glow.addColorStop(1, `rgba(${r},${g},${b},0)`)
      pen.fillStyle = glow
      pen.fillRect(0, 0, w, h)
    }
    const size = 1.05 + .15 * t
    for (const c of covers) {
      pen.globalAlpha = c.level * .55
      pen.drawImage(c.image, w * (1 - size) / 2, h * (1 - size) / 2, w * size, h * size)
    }
  }
  function tick() {
    const now = performance.now(), passed = Math.min(1, (now - last) / 1000)
    last = now
    if (!calm.matches) clock += Math.min(.2, passed)
    festive = towards(festive, wanted, passed / 1.2)
    for (const c of covers) c.level = towards(c.level, c.goal, passed / .8)
    covers = covers.filter(c => c.level || c.goal)
    const fading = festive !== wanted || covers.some(c => c.level !== c.goal)
    const moving = !calm.matches && !document.hidden && document.hasFocus()
    if (fading || beat++ % 2 === 0 && moving) paint()
    const bouncing = bounce(now)
    timer = fading || moving || bouncing ? setTimeout(tick, fading || bouncing && moving ? 50 : 100) : 0
    if (!bouncing) beat = 0
  }
  /** Three bouncing bars over the artwork of the playing song. */
  function bounce(now) {
    const body = document.body.classList
    if (calm.matches || document.hidden || !body.contains('playing') || body.contains('full')) return false
    for (const box of document.querySelectorAll('.on > .art > .bars'))
      [420, 300, 520].forEach((ms, i) => { box.children[i].style.transform = `scaleY(${(.625 - .375 * Math.cos(Math.PI * now / ms)).toFixed(2)})` })
    return true
  }
  function wake() {
    if (timer) return
    last = performance.now()
    tick()
  }
  function fit() {
    canvas.width = 160
    canvas.height = Math.max(1, Math.round(160 * innerHeight / innerWidth))
    paint()
  }
  addEventListener('resize', fit)
  addEventListener('focus', wake)
  document.addEventListener('visibilitychange', wake)
  fit(); wake()

  return {
    wake,
    festive(on) { wanted = on ? 1 : 0; wake() },
    cover(next = '') {
      if (url === next) return
      url = next
      const show = image => {
        if (url !== next) return
        for (const c of covers) c.goal = 0
        if (image) covers.push({ image, level: 0, goal: 1 })
        wake()
      }
      if (!next) return show(null)
      const image = new Image()
      image.onload = () => {
        const small = Object.assign(document.createElement('canvas'), { width: 128, height: 80 })
        const brush = small.getContext('2d', { willReadFrequently: true })
        const size = Math.max(160 / image.width, 160 / image.height)
        // Bright covers are toned down so white text stays readable
        brush.filter = 'blur(9px) saturate(1.5) brightness(.72)'
        brush.drawImage(image, 64 - image.width * size / 2, 40 - image.height * size / 2, image.width * size, image.height * size)
        show(small)
      }
      image.onerror = () => show(null)
      image.src = next
    }
  }
})()

/** Fills list rows as they come near and empties them again when they are far away. */
const nearby = box => box.nearby ||= new IntersectionObserver(all => {
  for (const e of all) if (e.isIntersecting) e.target.fill()
  else if (!e.target.contains(document.activeElement) || e.target === document.activeElement) e.target.empty()
}, { root: box.closest('.scroll'), rootMargin: '700px 0px' })

/** Long titles travel there and back once, and again under the mouse, instead of being cut off. */
const marquees = new ResizeObserver(all => all.forEach(e => measure(e.target)))
function measure(node) {
  const text = node.firstElementChild
  if (!text) return
  const hidden = text.offsetWidth - node.clientWidth
  text.classList.toggle('travel', hidden > 2)
  text.style.setProperty('--hidden', `${-hidden}px`)
  text.style.animationDuration = `${6 + hidden / 25}s`
}
function marquee(node, words) {
  if (node.words === words) return
  node.words = words
  const text = Object.assign(document.createElement('span'), { textContent: words })
  node.replaceChildren(text)
  motion(text, [{ opacity: 0 }, { opacity: 1 }], { duration: 300 })
  measure(node)
  marquees.observe(node)
}

/** Bends whatever is behind the edges of the glass, like the LENS shader on Android. */
function lens(node, radius, edge = 22, amount = 26) {
  const NS = 'http://www.w3.org/2000/svg'
  const make = (tag, props, ...children) => {
    const part = document.createElementNS(NS, tag)
    for (const [k, v] of Object.entries(props)) part.setAttribute(k, v)
    part.append(...children)
    return part
  }
  const id = `lens-${node.id || node.className}`
  const map = make('feImage', { result: 'map', x: 0, y: 0, preserveAspectRatio: 'none' })
  const filter = make('filter', { id, filterUnits: 'userSpaceOnUse', x: 0, y: 0, 'color-interpolation-filters': 'sRGB' }, map,
    make('feDisplacementMap', { in: 'SourceGraphic', in2: 'map', scale: amount * 2, xChannelSelector: 'R', yChannelSelector: 'G' }))
  document.body.append(make('svg', { width: 0, height: 0, style: 'position:absolute' }, filter))
  const canvas = document.createElement('canvas'), pen = canvas.getContext('2d')

  function draw() {
    const w = node.offsetWidth, h = node.offsetHeight
    if (!w || !h) return
    canvas.width = w; canvas.height = h
    const pixels = pen.createImageData(w, h), data = pixels.data
    const hx = w / 2, hy = h / 2, r = Math.min(radius, hx, hy)
    for (let y = 0, at = 0; y < h; y++) for (let x = 0; x < w; x++, at += 4) {
      const cx = x + .5 - hx, cy = y + .5 - hy
      const qx = Math.abs(cx) - (hx - r), qy = Math.abs(cy) - (hy - r)
      const corner = qx > 0 && qy > 0, far = corner ? Math.hypot(qx, qy) : Math.max(qx, qy)
      const t = Math.min(1, Math.max(0, 1 + (far - r) / edge))
      const push = t * t / 2
      const nx = corner ? qx / far : qx > qy ? 1 : 0, ny = corner ? qy / far : qx > qy ? 0 : 1
      data[at] = 127.5 - nx * Math.sign(cx) * push * 255
      data[at + 1] = 127.5 - ny * Math.sign(cy) * push * 255
      data[at + 3] = 255
    }
    pen.putImageData(pixels, 0, 0)
    for (const part of [map, filter]) { part.setAttribute('width', w); part.setAttribute('height', h) }
    map.setAttribute('href', canvas.toDataURL())
    node.style.backdropFilter = `blur(9px) saturate(1.4) url(#${id})`
  }
  let waiting
  new ResizeObserver(() => { cancelAnimationFrame(waiting); waiting = requestAnimationFrame(draw) }).observe(node)
}
