// Clicks through the real app on an Android emulator: node android/tests/check.js app.apk [released.apk]
// With a released version it also checks that the new app installs over it and keeps the library.
const { execFileSync } = require('child_process'), fs = require('fs'), os = require('os'), path = require('path')
const [apk, released] = process.argv.slice(2), APP = 'com.icetify', SHOTS = process.env.SHOTS || path.join(os.tmpdir(), 'icetify-screens')
const adb = (...a) => execFileSync('adb', a, { encoding: 'utf8', timeout: 180000, maxBuffer: 64 << 20, stdio: ['ignore', 'pipe', 'pipe'] })
const sh = line => adb('shell', line).trim(), quiet = f => { try { return f() } catch { return '' } }
const wait = ms => new Promise(r => setTimeout(r, ms))
let bad = 0, good = 0, shots = 0, pid = '', errors = []
const ok = (name, pass, extra = '') => {
  pass ? good++ : bad++; console.log(pass ? 'ok  ' : 'BAD ', name, pass ? '' : extra)
  if (!pass) errors.push(`${name}: ${extra}`)
}
// Things that depend on YouTube, which often turns GitHub's computers away, are only reported
const note = text => console.log(process.env.GITHUB_ACTIONS ? `::warning::${text}` : `note ${text}`)
function shot(name) {
  const png = quiet(() => execFileSync('adb', ['exec-out', 'screencap', '-p'], { timeout: 60000, maxBuffer: 64 << 20 }))
  if (png.length) fs.writeFileSync(path.join(SHOTS, `${String(++shots).padStart(2, '0')}-${name}.png`), png)
}

// ---- what is on the screen ----
const plain = s => s.replace(/&quot;/g, '"').replace(/&apos;/g, "'").replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&#(\d+);/g, (_, n) => String.fromCodePoint(+n)).replace(/&amp;/g, '&')
function read(xml) {
  return [...xml.matchAll(/<node ([^>]*)>/g)].map(([, a]) => {
    const get = k => plain((new RegExp(`(?:^| )${k}="([^"]*)"`).exec(a) || [])[1] || ''), b = get('bounds').match(/-?\d+/g)?.map(Number) || [0, 0, 0, 0]
    return { text: get('text'), about: get('content-desc'), kind: get('class'), app: get('package'), x: (b[0] + b[2]) / 2 | 0, y: (b[1] + b[3]) / 2 | 0, seen: b[2] > b[0] && b[3] > b[1] }
  }).filter(n => n.seen)
}
/** Everything on the screen. Android gives no answer while something moves, so it is asked again. */
async function screen() {
  for (let i = 0; i < 6; i++) {
    const xml = quiet(() => sh('rm -f /sdcard/ui.xml; uiautomator dump /sdcard/ui.xml >/dev/null 2>&1; cat /sdcard/ui.xml')), all = read(xml)
    // A slow emulator complains about its own apps; that is not our problem
    const slow = all.find(n => /isn't responding|keeps stopping/.test(n.text) && !/icetify/i.test(n.text)), go = slow && all.find(n => /^(Wait|Close app)$/.test(n.text))
    if (go) sh(`input tap ${go.x} ${go.y}`)
    else if (all.length) return all
    await wait(700)
  }
  return []
}
const running = () => quiet(() => sh(`pidof ${APP}`))
const is = what => n => n.text === what || n.about === what
/** Waits until something with this text is on the screen; `last` takes the lowest one, like a tab at the bottom. */
async function find(what, { time = 15, last = false } = {}) {
  const end = Date.now() + time * 1000
  do {
    const hits = (await screen()).filter(typeof what === 'string' ? is(what) : what)
    if (hits.length) return last ? hits.reduce((a, b) => b.y >= a.y ? b : a) : hits[0]
    if (!running()) return // it crashed, so there is nothing to wait for
    await wait(400)
  } while (Date.now() < end)
}
async function tap(what, options) {
  const n = await find(what, options)
  if (!n) { ok(`"${what}" can be tapped`, false, 'it is not on the screen'); shot('missing'); return false }
  sh(`input tap ${n.x} ${n.y}`)
  await wait(900)
  return true
}
/** For sheets that open halfway: swipes up when the text is still below the edge. */
async function reach(what) {
  for (let i = 0; i < 3 && running() && !await find(what, { time: 3 }); i++) { sh('input swipe 540 1700 540 700 300'); await wait(900) }
  return tap(what, { time: 3 })
}
/** Goes back until the main screen shows, however many sheets are open. */
async function home() {
  for (let i = 0; i < 4 && running() && !await find('Search songs', { time: 3 }); i++) { sh('input keyevent 4'); await wait(900) }
}
const tab = name => tap(name, { last: true })
const see = async (name, what, options) => { const n = await find(what, options); ok(name, !!n, 'it is not on the screen'); if (!n) shot('missing'); return n }

// ---- the app ----
/** What Android wrote down about crashes and freezes. Clearing that log doesn't always work, so older lines are remembered and left out. */
let earlier = new Set()
const logged = () => [quiet(() => adb('logcat', '-d', '-b', 'crash', '-v', 'brief')), quiet(() => sh(`logcat -d -b events -s am_anr | grep ${APP} || true`))].join('\n').split('\n').filter(l => l.trim() && !l.startsWith('---------'))
const problems = () => logged().filter(l => !earlier.has(l)).join('\n')
function alive(when) {
  const now = running(), log = problems()
  const fine = now !== '' && (!pid || now === pid) && !log.includes(APP)
  ok(`still running after ${when}`, fine, `process ${pid || '-'} is now ${now || 'gone'}\n${log.slice(0, 6000)}`)
  if (!fine) { shot('crashed'); throw Error('The rest was skipped') }
  pid = now
}
/** Whether Android's own system crashed and took the app with it. A crash of the app itself always counts. */
function androidDied() {
  const log = problems().split('\n'), whose = l => /\( *(\d+)\)/.exec(l)?.[1]
  const own = log.filter(l => l.includes(APP)).some(l => !log.some(x => whose(x) === whose(l) && x.includes('DeadSystem')))
  return !own && log.some(l => l.includes('FATAL EXCEPTION IN SYSTEM PROCESS'))
}
/** Android starts its system again by itself after a crash. */
async function androidBack() {
  for (let i = 0; i < 90 && !quiet(() => sh('dumpsys user')).includes('RUNNING_UNLOCKED'); i++) await wait(2000)
  await wait(20000)
  quiet(() => sh('input keyevent 82; wm dismiss-keyguard'))
}
async function open() {
  sh(`am start -W -n ${APP}/.MainActivity`)
  pid = ''
  return find('Search songs', { time: 60 })
}
const stop = () => { sh(`am force-stop ${APP}`); pid = '' }

const song = (id, title, artist) => ({ id, title, artist, art: '', explicit: title === 'Third song' })
const favorites = [song('aaaaaaaaaa1', 'First song', 'Someone'), song('aaaaaaaaaa2', 'Second song', 'Somebody & Friends'), song('aaaaaaaaaa3', 'Third song', 'Someone')]
/** Fills the library the way the app saves it, so nothing has to be downloaded first. */
function fill() {
  const data = { favs: favorites, recent: favorites.slice(1), playlists: [{ name: 'Test list', art: '', tracks: favorites.slice(0, 2) }] }
  const safe = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')
  const file = path.join(SHOTS, 'icetify.xml'), dir = `/data/data/${APP}/shared_prefs`
  fs.writeFileSync(file, `<?xml version='1.0' encoding='utf-8' standalone='yes' ?>\n<map>\n${Object.entries(data).map(([k, v]) => `<string name="${k}">${safe(JSON.stringify(v))}</string>`).join('\n')}\n</map>\n`)
  adb('push', file, '/data/local/tmp/icetify.xml')
  fs.unlinkSync(file)
  sh(`mkdir -p ${dir} && cp /data/local/tmp/icetify.xml ${dir}/icetify.xml && chown -R $(stat -c %u:%g /data/data/${APP}) ${dir} && chmod 771 ${dir} && chmod 660 ${dir}/icetify.xml && restorecon -R ${dir}`)
}
const install = file => { try { return adb('install', '-r', '-g', file).includes('Success') ? '' : 'no success' } catch (e) { return String(e.stderr || e.stdout || e.message).trim() } }

async function main() {
  if (!apk) throw Error('Which APK? node android/tests/check.js app.apk [released.apk]')
  // The test wipes the app's library, so it never runs on a real phone
  if (![sh('getprop ro.kernel.qemu'), sh('getprop ro.boot.qemu')].includes('1')) throw Error('This is a real phone. The test deletes the library, so it only runs on an emulator.')
  fs.mkdirSync(SHOTS, { recursive: true })
  adb('root'); adb('wait-for-device'); await wait(1000)
  console.log('Android', sh('getprop ro.build.version.release'))
  quiet(() => adb('uninstall', APP))
  sh('settings put system accelerometer_rotation 0; settings put system user_rotation 0; settings put secure immersive_mode_confirmations confirmed')

  if (released) {
    const old = install(released)
    ok('the released version installs', !old, old)
    // Bugs of the released version can't be fixed here, and must not count against the new one
    if (!await open()) note('The released version does not open here')
    stop(); fill()
  }
  const failed = install(apk)
  ok(released ? 'the new version installs over the released one' : 'it installs', !failed, failed)
  if (failed) return
  if (!released) fill()
  earlier = new Set(logged())

  ok('it opens', !!await open(), 'no search field after a minute')
  alive('opening')
  await see('the home page says hello', n => /^(Picked for you|Play and heart)/.test(n.text)); shot('home')
  if (!await find(n => /^(You might like|Popular right now)$/.test(n.text), { time: 30 })) note('The home page found no songs here')
  shot('home-songs'); alive('the home page')
  await tab('Browse')
  const answer = await find(n => n.about === 'More options' || /^(Couldn't load songs|No songs found)/.test(n.text), { time: 45 })
  if (answer?.about !== 'More options') note(`Browse shows no songs here: ${answer?.text || 'still loading'}`)
  shot('browse'); alive('Browse')
  for (const genre of ['Electronic', 'Pop']) if (await tap(genre)) await wait(1500)
  alive('switching genres')

  if (await tap(n => n.kind === 'android.widget.EditText')) {
    sh('input text hello')
    await see('typing starts a search', 'Clear search'); shot('search')
    await tap('Clear search')
    if (quiet(() => sh('dumpsys input_method')).includes('mInputShown=true')) { sh('input keyevent 4'); await wait(800) }
    alive('searching')
  }

  await tab('Favorites')
  await see('favorites are there', 'First song'); await see('all of them', 'Third song'); shot('favorites')
  await tab('Recent')
  await see('recent songs are there', 'Second song')
  await tab('Playlists')
  await see('playlists are there', 'Test list'); await see('with their songs counted', '2 songs')
  if (await tap('Test list')) { await see('a playlist opens', 'Second song'); shot('playlist'); await tap('Back') }
  alive('looking at the library')

  await tab('Favorites')
  const third = await find('Third song')
  const menu = third && (await screen()).filter(n => n.about === 'More options').sort((a, b) => Math.abs(a.y - third.y) - Math.abs(b.y - third.y))[0]
  if (menu) {
    sh(`input tap ${menu.x} ${menu.y}`); await wait(1200)
    await see('the song menu opens', 'Play next'); await see('songs can be turned down', 'Not for me'); shot('menu')
    await reach('Add to Test list'); await home()
    await tab('Playlists')
    await see('the song is in the playlist', '3 songs')
  } else ok('songs have a menu', false)
  alive('the song menu')

  await tab('Favorites')
  if (await tap('First song')) {
    await see('the player shows up', 'Next song', { time: 20 })
    let plays = false
    for (let i = 0; i < 15 && !plays; i++) { plays = /state=(PLAYING|PlaybackState \{state=(3|PLAYING))/.test(quiet(() => sh(`dumpsys media_session | grep -A12 ${APP}`))); if (!plays) await wait(2000) }
    if (!plays) note('No song played here; YouTube probably turned this computer away')
    alive('playing'); shot('playing')
    sh('input keyevent 127'); await wait(800) // pause, so the screen holds still
    const bar = await find('Next song', { last: true })
    if (bar) {
      sh(`input tap ${bar.x / 3 | 0} ${bar.y}`); await wait(1500)
      await see('the big player opens', 'Close player'); shot('player')
      await tap('Close player')
    }
    alive('the big player')
  }

  const settings = await find('Settings', { time: 3 })
  if (settings) {
    sh(`input tap ${settings.x} ${settings.y}`); await wait(1200)
    await see('the settings open', 'Equalizer'); shot('settings')
    if (await reach('Equalizer')) { if (await reach('Bass boost')) ok('the equalizer opens', true); shot('equalizer') }
    await home()
    alive('the settings')
  } else console.log('     this version has no settings yet')

  sh('settings put system user_rotation 1'); await wait(3000)
  await see('it works sideways', 'Search songs', { time: 30 }); shot('sideways')
  sh('settings put system user_rotation 0'); await wait(3000)
  alive('turning the phone')
  sh('input keyevent 3'); await wait(1500)
  ok('it comes back from the home screen', !!await open()); alive('coming back')

  stop()
  ok('it opens a second time', !!await open()); alive('a restart')
  await tab('Playlists')
  await see('the library was saved', '3 songs'); shot('restarted')
}
const run = () => main().catch(e => ok('the test got to the end', false, e.message))
run().then(async () => {
  if (bad && androidDied()) {
    note('Android itself crashed on this virtual phone, so the test starts over once')
    good = bad = 0; errors = []; pid = ''
    await androidBack(); await run()
  }
  // Shown on the run's page, where nobody has to sign in to read it
  if (process.env.GITHUB_ACTIONS) for (const e of errors) console.log('::error::' + e.slice(0, 3000).replace(/%/g, '%25').replace(/\r/g, '').replace(/\n/g, '%0A'))
  console.log(`${good} passed, ${bad} failed`); process.exit(bad ? 1 : 0)
})
