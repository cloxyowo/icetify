// Behaviour checks: plays scripts in hidden windows and looks at what the app did. Needs Node and the internet.
//   cargo build --release --features driver; node tests/check.js [group...]
// Every group is its own process with its own data folder.
const { spawn } = require('child_process'), fs = require('fs'), path = require('path'), http = require('http'), os = require('os')
const EXE = process.env.EXE || path.join(__dirname, '../target/release/icetify.exe')
const SEC = 200, RATE = 8000, wav = Buffer.alloc(44 + SEC * RATE, 128)
wav.write('RIFF', 0); wav.writeUInt32LE(36 + SEC * RATE, 4); wav.write('WAVEfmt ', 8); wav.writeUInt32LE(16, 16); wav.writeUInt16LE(1, 20); wav.writeUInt16LE(1, 22)
wav.writeUInt32LE(RATE, 24); wav.writeUInt32LE(RATE, 28); wav.writeUInt16LE(1, 32); wav.writeUInt16LE(8, 34); wav.write('data', 36); wav.writeUInt32LE(SEC * RATE, 40)
// The same with a deep tone, for the equalizer
const deep = Buffer.from(wav); for (let i = 44; i < deep.length; i++) deep[i] = 128 + Math.round(12 * Math.sin(2 * Math.PI * 62 * (i - 44) / RATE))
let asked = {}
const server = http.createServer((q, r) => {
  asked[q.url] = (asked[q.url] || 0) + 1
  if (q.url === '/cover.png') return r.end(fs.readFileSync(path.join(__dirname, '../assets/icon.png')))
  if (q.url === '/broken') { r.writeHead(403); return r.end() }
  const m = /bytes=(\d+)-(\d*)/.exec(q.headers.range || ''), a = m ? +m[1] : 0, b = m && m[2] ? Math.min(+m[2], wav.length - 1) : wav.length - 1
  r.writeHead(m ? 206 : 200, { 'Content-Type': 'audio/wav', 'Accept-Ranges': 'bytes', 'Content-Length': b - a + 1, ...(m && { 'Content-Range': `bytes ${a}-${b}/${wav.length}` }) })
  r.end((q.url === '/deep.wav' ? deep : wav).subarray(a, b + 1))
})
const song = (i, n = 'Song') => ({ id: `${n}${String(i).padStart(11 - n.length, '0')}`, title: `${n} ${i}`, artist: i % 3 ? 'Someone' : 'Somebody & Friends', art: '', explicit: i % 4 === 0 })
const list = (n, name) => Array.from({ length: n }, (_, i) => song(i, name))
const lib = (extra = {}) => ({ favorites: list(20), recent: [], playlists: [{ name: 'Mix', art: '', tracks: list(6, 'Mix') }], queue: [], index: 0, shuffle: false, repeat: 0, volume: 1, style: 'Glow', offsets: {}, festive: false, at: 0, autoplay: false, ...extra })
let bad = 0, good = 0
const ok = (name, pass, extra = '') => { pass ? good++ : bad++; console.log(pass ? 'ok  ' : 'BAD ', name, pass ? '' : JSON.stringify(extra)) }
function run(name, steps, { data = lib(), tone = '/a.wav', env = {}, dir } = {}) {
  dir ||= path.join(os.tmpdir(), `icetify-${name}-${process.pid}`); fs.mkdirSync(dir, { recursive: true })
  if (data) fs.writeFileSync(path.join(dir, 'library.json'), typeof data === 'string' ? data : JSON.stringify(data))
  const file = path.join(dir, 'steps.txt'); fs.writeFileSync(file, steps + '\nquit\n')
  return new Promise(done => {
    const p = spawn(EXE, { env: { ...process.env, ICETIFY_HIDDEN: '1', ICETIFY_DATA: dir, ICETIFY_DRIVE: file, ICETIFY_TONE: `http://127.0.0.1:${server.address().port}${tone}`, ...env } })
    let out = '', err = ''; p.stdout.on('data', d => out += d); p.stderr.on('data', d => err += d)
    const stop = setTimeout(() => { console.log('TIMEOUT', name); p.kill() }, 50000)
    p.on('exit', code => {
      clearTimeout(stop)
      const s = {}; for (const l of out.split('\n')) { const m = /^(\w+) (\{.*\})/.exec(l.trim()); if (m) s[m[1]] = JSON.parse(m[2]); else if (l.trim()) console.log(`  [${name}]`, l.trim()) }
      if (code !== 0 || err) ok(`${name} ends well`, false, [code, err.slice(0, 400)])
      let saved = null; try { saved = JSON.parse(fs.readFileSync(path.join(dir, 'library.json'))) } catch { }
      done({ s, saved, dir, out })
    })
  })
}
const play = 'tap Go(Favorites)\nwait 700\ntap Row(2)\nuntil playing true\nuntil loading false\nwait 100\n'
// A stand-in for the Discord app. Keeps what it is told; only knows Icetify.
const APP = '1584943143709839445'
function discord(name) {
  const pipe = `\\\\.\\pipe\\icetify-test-${name}-${process.pid}`, got = [], open = new Set(), d = { pipe, got, left: 0 }
  const send = (s, kind, v) => { const t = Buffer.from(JSON.stringify(v)), h = Buffer.alloc(8); h.writeUInt32LE(kind, 0); h.writeUInt32LE(t.length, 4); s.write(Buffer.concat([h, t])) }
  const server = require('net').createServer(s => {
    let all = Buffer.alloc(0); open.add(s); s.on('error', () => { }); s.on('close', () => { open.delete(s); d.left++ })
    s.on('data', x => { all = Buffer.concat([all, x])
      while (all.length >= 8 && all.length >= 8 + all.readUInt32LE(4)) {
        const kind = all.readUInt32LE(0), v = JSON.parse(all.subarray(8, 8 + all.readUInt32LE(4))); all = all.subarray(8 + all.readUInt32LE(4))
        if (kind === 0) { if (v.client_id === APP && !d.refuse) send(s, 1, { cmd: 'DISPATCH', evt: 'READY' }); else { send(s, 2, { code: 4000, message: 'Invalid Client ID' }); s.end() } }
        else if (kind === 1) { got.push(v.args); send(s, 3, { hello: 1 }); send(s, 1, { cmd: v.cmd, nonce: v.nonce, evt: null }) }
        else d.pong = kind === 4 && v.hello === 1
      } })
  })
  d.start = () => new Promise(r => server.listen(pipe, r)); d.stop = () => { for (const s of open) s.destroy(); server.close() }
  return d
}
const groups = {
  async discord() {
    const d = discord('a'), on = lib({ discord: true }); await d.start()
    const { s } = await run('discord', `${play}until discord Showing on Discord\nstate on\ntap Next song\nwait 200\ntap Next song\nwait 200\ntap Next song\nuntil index 5\nuntil loading false\nwait 1500\nclick 850 783\nwait 1500\ntap Toggle\nuntil discord Nothing playing\nstate off\ntap Toggle\nuntil discord Showing on Discord`, { data: on, env: { ICETIFY_DISCORD: d.pipe } })
    await new Promise(r => setTimeout(r, 200)); d.stop()
    const a = d.got.map(g => g.activity), at = x => Date.now() - x.timestamps.start
    ok('discord shows the song', a[0]?.type === 2 && a[0].details === 'Song 2' && a[0].state === 'Someone' && a[0].timestamps.end - a[0].timestamps.start === SEC * 1000 && Number.isInteger(d.got[0].pid), a[0])
    ok('discord skips songs in passing', !a.some(x => x && ['Song 3', 'Song 4'].includes(x.details)) && a.some(x => x?.details === 'Song 5'), a.map(x => x?.details))
    const fives = a.filter(x => x?.details === 'Song 5')
    ok('discord follows seeking', fives.length >= 2 && fives[0].timestamps.start - fives[1].timestamps.start > 60000, fives)
    ok('discord clears when paused', a.at(-2) === null && a.at(-1)?.details === 'Song 5' && a.length <= 6, a.map(x => x?.details ?? x))
    ok('discord ping is answered', d.pong === true)
    ok('discord is left at the end', d.left === 1, d.left)
  },
  async discordoff() {
    const d = discord('b'), late = discord('c'), env = { ICETIFY_DISCORD: d.pipe }; await d.start()
    const none = await run('discordoff', `${play}wait 1500\nstate a`, { env })
    ok('discord stays off by itself', d.got.length === 0 && d.left === 0 && none.s.a.discord === 'Off', none.s.a.discord)
    const no = discord('d'); no.refuse = true; await no.start()
    const bad = await run('discordbad', `${play}until discord Discord doesn't know Icetify anymore\nstate a`, { data: lib({ discord: true }), env: { ICETIFY_DISCORD: no.pipe } }); no.stop()
    ok('discord refuses the app', bad.s.a.discord.includes("doesn't know") && bad.s.a.playing && no.got.length === 0, bad.s.a.discord)
    const { s, saved } = await run('discordset', `${play}tap Settings\nwait 300\nstate open\ntap DiscordOn\nuntil discord Showing on Discord\nstate on\ntap DiscordOn\nwait 1200\nstate out\ntap DiscordOn\nuntil discord Showing on Discord\nkey Escape\nwait 600`, { env })
    ok('discord settings', s.open.dialog && s.open.discord === 'Off' && s.on.discord.startsWith('Showing') && s.out.discord === 'Off' && d.got.length === 2 && d.left === 2 && saved.discord === true, [s.on?.discord, s.out?.discord, d.got.length, d.left, saved.discord])
    d.stop()
    setTimeout(late.start, 5000)
    const w = await run('discordlate', `${play}until discord Open Discord on this PC to show your songs\nstate shut\nuntil discord Showing on Discord\nstate shown`, { data: lib({ discord: true }), env: { ICETIFY_DISCORD: late.pipe } })
    late.stop()
    ok('discord opened later', w.s.shut.discord.startsWith('Open') && w.s.shown.discord.startsWith('Showing') && late.got.length === 1, [w.s.shut.discord, w.s.shown.discord])
  },
  async equalizer() {
    const louder = (a, b) => 10 * Math.log10((b.heard[2] - a.heard[2]) / (b.heard[1] - a.heard[1])), near = (x, y) => Math.abs(x - y) < 0.7
    const { s, saved } = await run('equalizer', `${play}wait 600\nstate a\nwait 1000\nstate b\ntap Equalizer\nwait 500\ntap Preset(1)\nwait 1200\nstate c\nwait 1000\nstate d
tap Preset(0)\nwait 600\nmove 451 508\ndown\nmove 451 440\nwait 50\nup\nwait 1200\nstate e\nwait 1000\nstate f\ntap Preset(4)\nwait 200\nstate jazz\ntap Custom\nwait 200\nstate own
key Escape\nwait 500\ntap Next song\nuntil index 3\nuntil loading false\nwait 1500\nstate g\nwait 1000\nstate h\ntap Settings\nwait 400\ntap Equalizer\nwait 400\ntap EqualizerOn\nwait 1200\nstate i\nwait 1000\nstate j\nwait 500`, { tone: '/deep.wav' })
    ok('equalizer off changes nothing', s.a.sound === 'Off' && near(louder(s.a, s.b), 0), louder(s.a, s.b))
    ok('bass boost makes the bass louder', s.d.sound === 'Bass boost' && near(louder(s.c, s.d), 4.2), louder(s.c, s.d))
    ok('a band can be dragged', s.f.sound === 'Custom' && s.f.equalizer.bands[1] === 12 && near(louder(s.e, s.f), 6), [s.f.equalizer, louder(s.e, s.f)])
    ok('own settings outlast a preset', s.jazz.sound === 'Jazz' && s.own.sound === 'Custom' && s.own.equalizer.bands[1] === 12, s.own.equalizer)
    ok('the equalizer stays for the next song', s.h.index === 3 && near(louder(s.g, s.h), 6), louder(s.g, s.h))
    ok('the equalizer can be switched off', s.j.sound === 'Off' && near(louder(s.i, s.j), 0) && saved.equalizer.on === false && saved.equalizer.own[1] === 12, [louder(s.i, s.j), saved.equalizer])
    const k = await run('equalizerkeys', 'tap Equalizer\nwait 400\n' + 'key Tab\n'.repeat(15) + 'key Up\nkey Up\nkey Down\nwait 100\nstate a\nwait 600', { data: lib({ queue: list(3), equalizer: { on: true, bands: [2, 'x'], own: [] } }) })
    ok('arrow keys move a band', k.s.a.sound === 'Custom' && k.s.a.equalizer.bands.filter(v => v !== 0).length <= 2 && k.s.a.equalizer.bands.reduce((a, b) => a + b, 0) === 3, k.s.a.equalizer)
  },
  // Finding a song takes 3 seconds here
  async ahead() {
    const env = { ICETIFY_SLOW: '3000' }, six = lib({ queue: list(6), shuffle: true })
    const [a, b, c] = await Promise.all([
      run('ahead', `${play}until ahead Song0000003\nwait 3500\ntap Next song\nwait 1200\nstate next\ntap Next song\nwait 1200\nstate rushed\nuntil loading false\nstate late`, { env }),
      run('aheadmix', `wait 6500\ntap Toggle\nwait 2500\nstate first\nwait 5000\nstate plan\ntap Next song\nwait 1200\nstate next`, { data: six, env }),
      run('aheadwait', `${play}wait 2000\ntap Next song\nwait 200\nstate early\nwait 2500\nstate waited`, { env })])
    ok('next song is ready', a.s.next.index === 3 && a.s.next.playing && !a.s.next.loading, a.s.next)
    ok('skipping on still works', a.s.rushed.index === 4 && a.s.rushed.loading && a.s.late.index === 4 && a.s.late.playing, [a.s.rushed.index, a.s.rushed.loading, a.s.late.index])
    ok('last song of the last time is ready', b.s.first.index === 0 && b.s.first.playing && !b.s.first.loading, [b.s.first.loading, b.s.first.loaded, b.s.first.at])
    ok('shuffled song is ready', b.s.next.index !== 0 && b.s.next.loaded === b.s.plan.ahead && !b.s.next.loading, [b.s.plan.ahead, b.s.next.loaded, b.s.next.loading])
    ok('a song on its way is not asked for twice', a.s.next.playing && c.s.early.loading && c.s.waited.index === 3 && c.s.waited.playing && !c.s.waited.loading, [c.s.early.loading, c.s.waited.loading])
  },
  async cover() {
    const art = `http://127.0.0.1:${server.address().port}/cover.png`, tracks = list(3, 'Mix').map(t => ({ ...t, art }))
    const { s } = await run('cover', 'wait 300\ntap OpenList("Mix")\nwait 900\ntap Row(0)\nuntil loading false\nuntil layers 1\nwait 300\nstate on', { data: lib({ playlists: [{ name: 'Mix', art, tracks }] }) })
    ok('shared cover is sharp', s.on.cover >= 400, s.on.cover)
  },
  async basics() {
    const { s } = await run('basics', `wait 300\nstate idle\n${play}state row\ntap Toggle\nstate paused\ntap Toggle\nwait 200\nstate again\ntap Next song\nuntil index 3\nuntil loading false\nstate next
tap Previous song\nuntil index 2\nuntil loading false\ntap Repeat\nstate r1\ntap Repeat\nstate r2\ntap Repeat\nstate r3\ntap Shuffle Shuffle\nstate sh\ntap Next song\nwait 100\nstate rnd`)
    ok('starts idle', !s.idle.playing && !s.idle.queue.length)
    ok('click plays row 3', s.row.index === 2 && s.row.playing && !s.row.loading && s.row.queue.length === 20 && s.row.loaded === song(2).id, s.row)
    ok('pause and play buttons', !s.paused.playing && s.again.playing && s.again.at >= s.paused.at, [s.paused.at, s.again.at])
    ok('next', s.next.index === 3 && s.next.recent[0] === 'Song 3')
    ok('repeat goes through off, all, one', s.r1.repeat === 1 && s.r2.repeat === 2 && s.r3.repeat === 0)
    ok('shuffle never stays on the same song', s.sh.shuffle && s.rnd.index !== 2, s.rnd.index)
  },
  async queue() {
    const { s } = await run('queue', `${play}tap Go(Favorites)\nwait 300\ntap Menu(Track { id: "Song0000002"\nwait 400\ntap AddToQueue\nwait 400\nstate dup\nmove 1100 580\nwheel 99999\nwait 700\ntap Dequeue(20)\nwait 400\nstate undup
wheel -99999\nwait 700\ntap Dequeue(0)\nwait 400\nstate early\ntap Dequeue(1)\nuntil loading false\nstate self\ntap Menu(Track { id: "Song0000003"\nwait 400\ntap PlayNext\nwait 300\nstate then
tap Menu(Track { id: "Song0000003"\nwait 400\nclick 300 700\nwait 400\nstate outside`)
    ok('the same song twice in the queue', s.dup.queue.length === 21 && s.dup.index === 2)
    ok('removing the copy keeps playing', s.undup.queue.length === 20 && s.undup.playing && s.undup.index === 2 && s.undup.loaded === song(2).id)
    ok('removing an earlier song shifts the index', s.early.index === 1 && s.early.playing && s.early.queue[1] === 'Song 2')
    ok('removing the playing song plays the next', s.self.index === 1 && s.self.loaded === song(3).id && s.self.playing, s.self)
    ok('play next', s.then.queue[2] === 'Song 3' && !s.then.dialog && s.then.queue.length === 19)
    ok('click outside closes the menu', !s.outside.dialog && s.outside.playing)
  },
  async player() {
    const { s } = await run('player', `${play}tap OpenFull\nwait 900\nstate open\nmove 264 300\ndown\nmove 230 300\nwait 30\nmove 180 300\nwait 30\nmove 90 300\nwait 30\nup\nuntil index 3\nuntil loading false\nwait 700\nstate swiped
move 264 300\ndown\nmove 250 300\nwait 20\nup\nwait 500\nstate small\nclick 264 605\nwait 400\nstate seek\ntap Shift(0.5)\ntap Shift(0.5)\nstate shift\nwait 100\ntap Shift(0.0)\nwait 100\nstate reset\nkey Escape\nwait 60\nstate closing\ntap OpenFull\nwait 600\nstate reopened
tap Close player\nwait 500\nstate closed\nmove 600 400\nwheel 300\nwait 500\nstate below`)
    ok('cover opens the player', s.open.full)
    ok('swipe skips', s.swiped.index === 3 && s.swiped.full, s.swiped.index)
    ok('a small swipe does not', s.small.index === 3)
    ok('seek', Math.abs(s.seek.at - 100) < 3, s.seek.at)
    ok('lyrics offset', s.shift.offset === 1 && s.reset.offset === 0, [s.shift.offset, s.reset.offset, s.reset.down])
    ok('closes and reopens halfway', !s.closing.full && s.reopened.full && !s.closed.full)
    ok('list scrolls again afterwards', s.below.scroll > 200, s.below.scroll)
  },
  async lists() {
    const { s, saved } = await run('lists', `tap Go(Favorites)\ntap Go(Recent)\ntap Go(Browse)\ntap Go(Favorites)\ntap OpenList("Mix")\nwait 800\nstate fast\ntap Unlist("Mix00000000")\nwait 300\nstate less\ntap Heart(Track { id: "Mix00000001"\nwait 700\nstate liked
tap Menu(Track { id: "Mix00000002"\nwait 400\ntap Type\ntype New one\nkey Enter\nwait 400\nstate added\ntap OpenList("New one")\nwait 400\ntap Unlist(\nwait 400\nstate empty\ntap DeleteDialog\nwait 400\nstate ask\ntap DeleteList\nwait 600\nstate deleted
tap OpenList("Mix")\nwait 500\ntap ShuffleAll\nuntil loading false\nstate mixed\nwait 500`)
    ok('fast switching ends in the right place', s.fast.open === 'Mix' && s.fast.rows.length === 6)
    ok('remove from playlist', s.less.rows.length === 5 && s.less.rows[0] === 'Mix 1')
    ok('heart puts it first in favorites', s.liked.favorites[0] === 'Mix 1' && s.liked.favorites.length === 21)
    ok('new playlist from the menu', JSON.stringify(s.added.playlists) === '[["Mix",5],["New one",1]]' && s.added.toast === 'Added to New one' && !s.added.dialog, s.added.playlists)
    ok('empty playlist', s.empty.rows.length === 0 && s.ask.dialog)
    ok('delete playlist goes home', s.deleted.playlists.length === 1 && s.deleted.tab === 'Home' && !s.deleted.dialog)
    ok('shuffle button', s.mixed.shuffle && s.mixed.queue.length === 5 && s.mixed.playing)
    ok('all of it is saved', saved.playlists.length === 1 && saved.favorites.length === 21 && saved.queue.length === 5 && saved.shuffle, saved)
  },
  async keyboard() {
    const { s } = await run('keyboard', `${play}key Space\nstate off\nkey Space\nwait 100\nstate on\nkey Ctrl+Right\nuntil index 3\nuntil loading false\nkey Ctrl+Left\nuntil index 2\nuntil loading false\nstate back
click 500 66\ntype hello world\nkey Space\nstate typed\nkey Ctrl+Backspace\nstate word\nkey Ctrl+a\nkey Backspace\nstate none\ntype abc\nkey Home\nkey Shift+Right\nkey Delete\nstate cut\ntap Clear\nstate clear\nkey Escape
click 600 20\nkey Tab\nkey Tab\nstate ring\nkey Enter\nwait 100\nstate entered\nkey Tab\nkey Tab\nkey Tab\nkey Tab\nkey Tab\nkey Tab\nstate far\ntap ImportDialog\nwait 300\nkey Tab\nkey Tab\nkey Enter\nwait 500\nstate dialog\nwait 100`)
    ok('space pauses and plays', !s.off.playing && s.on.playing)
    ok('ctrl and arrows skip', s.back.index === 2)
    ok('space types into the search field', s.typed.playing && s.typed.search.startsWith('hello world'), s.typed.search)
    ok('text editing', s.word.search.trim() === 'hello' && s.none.search === '' && s.cut.search === 'bc' && s.clear.search === '', [s.word.search, s.none.search, s.cut.search])
    ok('tab moves a ring and enter presses', s.ring.ring && s.ring.focus !== 0 && s.far.focus !== s.ring.focus)
    ok('tab stays inside a dialog', !s.dialog.dialog, s.dialog)
  },
  async endings() {
    const seek = 'click 934 782\nwait 100\n'
    const a = run('endings', `${play}tap Repeat\ntap Repeat\n${seek}wait 1500\nuntil loading false\nstate one\ntap Repeat\n${seek}until index 3\nuntil loading false\nstate next\nwait 200`)
    const b = run('last', `tap OpenList("Mix")\nwait 700\ntap Row(5)\nuntil playing true\nuntil loading false\n${seek}until playing false\nstate stopped\ntap Repeat\ntap Toggle\nuntil playing true\n${seek}until index 0\nuntil loading false\nstate around`)
    const { s } = await a, t = (await b).s
    ok('repeat one plays it again', s.one.index === 2 && s.one.playing && s.one.at < 3, [s.one.index, s.one.at])
    ok('the end plays the next song', s.next.index === 3 && s.next.playing)
    ok('stops after the last song', t.stopped.index === 5 && !t.stopped.playing, t.stopped)
    ok('repeat all starts over', t.around.index === 0 && t.around.playing, t.around)
  },
  async broken() {
    const { s } = await run('broken', `tap Go(Favorites)\nwait 700\ntap Row(2)\nuntil loading true\nuntil index 3\nuntil index 4\nuntil loading false\nwait 300\nstate given`, { tone: '/broken' })
    ok('broken songs are retried, skipped, then it gives up', s.given.index === 4 && !s.given.playing && !s.given.loading && s.given.toast === "Couldn't play this song" , s.given)
  },
  async saving() {
    const first = await run('saving', `${play}click 751 782\nwait 300\nclick 1180 758\nwait 100\nstate vol\ntap Sleep\nstate sleep\ntap Sleep\ntap Sleep\ntap Sleep\ntap Sleep\nstate nosleep\nwait 900`)
    ok('volume', first.s.vol.volume > .3 && first.s.vol.volume < .55 && first.saved.volume === first.s.vol.volume, first.s.vol.volume)
    ok('sleep timer goes round', first.s.sleep.sleep && !first.s.nosleep.sleep)
    const at = +fs.readFileSync(path.join(first.dir, 'position'), 'utf8')
    ok('position is saved', at > 98 && at < 106, at)
    const { s } = await run('saving', `wait 300\nstate start\nkey Space\nuntil playing true\nuntil loading false\nwait 200\nstate resumed`, { data: null, dir: first.dir })
    ok('resumes where it was', s.start.queue.length === 20 && !s.start.playing && s.resumed.at >= at - .5 && s.resumed.at < at + 4 && s.resumed.index === 2, [at, s.start.at, s.resumed.at])
    const hurt = await run('damaged', 'wait 100\nstate a', { data: '{"favorites": [{"id"' })
    ok('a damaged library is kept aside', fs.existsSync(path.join(hurt.dir, 'library.json.damaged')) && hurt.s.a.favorites.length === 0)
  },
  async import() {
    const { s } = await run('import', `tap ImportDialog\nwait 300\ntype https://example.com/x\ntap Import\nwait 300\nstate wrong\nkey Ctrl+a\ntype https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=x\nkey Enter\nuntil dialog false\nwait 600\nstate got\ntap ImportDialog\nwait 300\ntype Mix\nkey Enter\nwait 500\nstate made`)
    ok('a wrong link is refused', s.wrong.dialog && s.wrong.playlists.length === 1)
    ok('a name makes an empty playlist', s.made.open === 'Mix (2)' && s.made.playlists.length === 3 && !s.made.dialog && s.made.rows.length === 0, s.made.playlists)
    ok('a Spotify playlist arrives', s.got.playlists.length === 2 && s.got.playlists[1][1] > 20 && s.got.open === s.got.playlists[1][0] && s.got.rows.length > 20, s.got.playlists)
  },
  async autoplay() {
    const two = lib({ autoplay: true, playlists: [{ name: 'Mix', art: '', tracks: list(2, 'Mix') }] }), last = 'tap OpenList("Mix")\nwait 700\ntap Row(1)\nuntil playing true\nuntil loading false\n', seek = 'click 934 782\nwait 100\n'
    const [a, b, c, d, e] = await Promise.all([
      run('autoplay', `until unknown false\n${last}until long 12\nstate more\n${seek}until index 2\nuntil loading false\nstate on`, { data: two, env: { ICETIFY_RADIO: '5' } }),
      run('autoplaynext', `${last}tap Next song\nwait 100\nstate asked\nuntil index 2\nuntil loading false\nstate on`, { data: two, env: { ICETIFY_RADIO: '5' } }),
      run('autoplaynone', `${last}wait 1500\n${seek}until playing false\nuntil loading false\nwait 200\nstate end\ntap Next song\nuntil index 0\nuntil loading false\nstate around`, { data: two, env: { ICETIFY_RADIO: '0' } }),
      run('radio', `until unknown false\n${play}tap Menu(Track { id: "Song0000004"\nwait 400\ntap Radio\nuntil long 11\nuntil loading false\nstate other\nwait 1500\ntap Menu(Track { id: "Song0000004"\nwait 400\ntap Radio\nwait 200\nstate same\nuntil long 11\nstate again`, { env: { ICETIFY_RADIO: '5' } }),
      run('autoplayoff', `${last}tap Settings\nwait 400\ntap Autoplay\nwait 100\nkey Escape\nwait 1200\nstate off\nwait 500`, { data: { ...two, repeat: 1 }, env: { ICETIFY_RADIO: '5' } })])
    ok('similar songs join the queue', a.s.more.index === 1 && a.s.more.queue[2] === 'Radio 0' && a.s.more.playing, a.s.more.queue)
    ok('and play after the last one', a.s.on.index === 2 && a.s.on.playing && a.s.on.loaded === 'Radio000000', [a.s.on.index, a.s.on.loaded])
    ok('next waits for them while the music plays on', b.s.asked.index === 1 && b.s.asked.playing && b.s.asked.toast.startsWith('Finding') && b.s.on.index === 2 && b.s.on.playing, [b.s.asked.index, b.s.asked.toast])
    ok('without similar songs the music ends', c.s.end.index === 1 && !c.s.end.playing && !c.s.end.loading && c.s.end.toast.startsWith("Couldn't find") && c.s.around.index === 0, [c.s.end.index, c.s.end.toast, c.s.around.index])
    ok('radio starts with its song', d.s.other.queue[0] === 'Song 4' && d.s.other.queue[1] === 'Radio 0' && d.s.other.playing, d.s.other.queue)
    ok('radio of the playing song does not interrupt it', d.s.same.playing && !d.s.same.loading && d.s.same.at > 1.4 && d.s.again.long === 11 && d.s.again.index === 0, [d.s.same.loading, d.s.same.at, d.s.again.long])
    ok('autoplay is off with repeat and by its switch', e.s.off.long === 2 && !e.s.off.autoplay && e.saved.autoplay === false, [e.s.off.long, e.s.off.autoplay])
  },
  async home() {
    const env = { ICETIFY_RADIO: '30' }, on = lib({ autoplay: true, recent: list(6, 'Old') }), wait = 'until unknown false\nwait 900\n'
    const taste = p => JSON.parse(fs.readFileSync(path.join(p.dir, 'taste.json')))
    const [a, b, c, d] = await Promise.all([
      run('home', `${wait}state home\ntap OpenMix(1)\nwait 700\nstate mix\ntap KeepMix\nwait 500\nstate kept\ntap Go(Home)\nwait 500\nmove 340 300\nwait 400\ntap PlayMix(0)\nuntil loading false\nstate playing`, { data: on, env }),
      run('homesingle', `${wait}tap Go(Recent)\nwait 700\ntap Row(2)\nuntil long 26\nuntil loading false\nstate old\ntap Go(Favorites)\nwait 700\ntap Row(2)\nuntil loading false\nwait 1500\nstate fav\nclick 560 66\ntype daft punk\nwait 500\nuntil status Ready\nwait 900\ntap Row(1)\nuntil long 26\nuntil loading false\nstate found`, { data: on, env }),
      run('homelearns', `${wait}${play}wait 500\ntap Next song\nuntil index 3\nuntil loading false\nwait 300\nclick 934 782\nuntil index 4\nuntil loading false\nstate s\ntap Menu(Track { id: "Song0000005"\nwait 400\ntap NotForMe\nwait 300\nstate no`, { data: on, env }),
      run('homenew', 'wait 700\nstate a\ntap Go(Favorites)\nwait 300\ntap Go(Home)\nwait 300\nstate b', { data: '{}', env })])
    const mixes = a.s.home.mixes.map(m => m[0])
    ok('the app opens at home with mixes and songs', a.s.home.tab === 'Home' && mixes[0] === 'Your mix' && mixes.some(m => m.startsWith('Someone')) && a.s.home.rows.length === 20, [mixes, a.s.home.rows.length])
    ok('a mix opens and can be kept', a.s.mix.tab === 'Mix' && a.s.mix.rows.length > 5 && a.s.kept.playlists.length === 2 && a.s.kept.playlists[1][0] === mixes[1] && a.s.kept.tab === 'Playlist', [a.s.mix.rows.length, a.s.kept.playlists])
    ok('and plays from its card', a.s.playing.playing && a.s.playing.long === a.s.home.mixes[0][1], a.s.playing.long)
    ok('the page is kept for next time', taste(a).home.songs.length === 20)
    ok('a song outside a playlist is followed by picks', b.s.old.queue[0] === 'Old 2' && b.s.old.queue.slice(1).every(t => t.startsWith('Radio')), b.s.old.queue)
    ok('lists keep their order', b.s.fav.long === 20 && b.s.fav.index === 2 && b.s.fav.queue[3] === 'Song 3', b.s.fav.queue)
    ok('searched songs are followed by picks too', b.s.found.queue[0] === b.s.found.rows[1] && b.s.found.queue[1].startsWith('Radio') && b.s.found.playing, b.s.found.queue)
    const heard = Object.fromEntries(c.s.s.heard_songs.map(h => [h[0], h.slice(1).join()]))
    ok('it learns from plays and skips', heard['Song 2'] === '0,1' && heard['Song 3'] === '1,0', heard)
    ok('a song that is not for me leaves the queue', !c.s.no.queue.includes("Song 5") && c.s.no.playing && c.s.no.toast.startsWith('Got it') && c.s.no.favorites.length === 20, c.s.no.queue)
    ok('without any songs home shows the charts', a.s.home.unknown === false && d.s.a.unknown && d.s.a.tab === 'Home' && d.s.b.tab === 'Home' && !d.s.b.mixes.length)
  },
  async moving() {
    const drag = (x, from, to) => `move ${x} ${from}\ndown\nmove ${x} ${from + 10 * Math.sign(to - from)}\nwait 60\nmove ${x} ${(from + to) / 2}\nwait 60\nmove ${x} ${to}\nwait 100\n`, mix = 'tap OpenList("Mix")\nwait 900\n'
    const [a, b, c] = await Promise.all([
      run('moving', `${mix}${drag(600, 315, 455)}state held\nshot ${path.join(os.tmpdir(), 'icetify-held.png')}\nup\nwait 600\nstate down\n${drag(600, 595, 200)}up\nwait 500\nstate top\nmove 600 315\ndown\nmove 600 318\nup\nuntil playing true\nstate click\nwait 500`),
      run('movingqueue', `${mix}tap Row(1)\nuntil loading false\nwait 900\nstate before\n${drag(1100, 425, 495)}up\nwait 400\nstate one\n${drag(1100, 565, 425)}up\nwait 500\nstate two\ntap Next song\nuntil index 2\nuntil loading false\nstate next\nwait 500`),
      run('movingfar', `tap OpenList("Long")\nwait 900\nmove 600 315\ndown\nmove 600 400\nwait 50\nmove 600 815\nwait 2500\nup\nwait 500\nstate far\ntap Go(Favorites)\nwait 700\n${drag(600, 315, 455)}up\nwait 300\nstate fav\ntap OpenList("Mix")\nwait 900\nclick 600 20\n${'key Tab\n'.repeat(40)}state tabs`, { data: lib({ playlists: [{ name: 'Long', art: '', tracks: list(60, 'Long') }, { name: 'Mix', art: '', tracks: list(6, 'Mix') }] }) })])
    const n = l => l.map(t => +t.split(' ')[1]).join('')
    ok('a held song moves others aside', n(a.s.held.openRows) === '120345', a.s.held.openRows)
    ok('it stays where it is dropped', n(a.s.down.openRows) === '120345' && !a.s.down.playing && !a.s.down.dialog, a.s.down.openRows)
    ok('and can go to the top', n(a.s.top.openRows) === '412035' && n(a.saved.playlists[0].tracks.map(t => t.title)) === '412035', a.s.top.openRows)
    ok('a click still plays', a.s.click.playing && a.s.click.index === 0 && a.s.click.queue[0] === 'Mix 4', a.s.click.queue)
    ok('the playing song keeps playing in a sorted queue', b.s.before.index === 1 && b.s.one.queue[b.s.one.index] === 'Mix 1' && b.s.two.queue[b.s.two.index] === 'Mix 1' && b.s.two.playing && b.s.two.loaded === 'Mix00000001', [b.s.one.queue, b.s.one.index, b.s.two.queue, b.s.two.index])
    ok('next follows the new order', n(b.s.two.queue) === '210345' && b.s.next.loaded === 'Mix00000000', [b.s.next.queue, b.s.next.index])
    ok('the list scrolls along', c.s.far.openRows.indexOf('Long 0') > 12 && c.s.far.scroll > 400, [c.s.far.openRows.indexOf('Long 0'), c.s.far.scroll])
    ok('favorites keep their order', c.s.fav.favorites[0] === 'Song 0' && !c.s.fav.playing, c.s.fav.favorites.slice(0, 4))
  },
  async rename() {
    const { s, saved } = await run('rename', `tap OpenList("Mix")\nwait 700\ntap RenameDialog\nwait 400\nstate ask\ntype Other\nkey Enter\nwait 400\nstate taken\nkey Ctrl+a\ntype  Road trip \ntap Rename\nwait 500\nstate done\ntap RenameDialog\nwait 300\nkey Ctrl+a\nkey Backspace\nkey Enter\nwait 200\nstate none\nkey Escape\nwait 600`, { data: lib({ playlists: [{ name: 'Mix', art: '', tracks: list(6, 'Mix') }, { name: 'Other', art: '', tracks: [] }] }) })
    ok('renaming starts with the old name', s.ask.dialog && s.ask.typed === 'Mix', s.ask.typed)
    ok('a name that is taken is refused', s.taken.dialog && s.taken.playlists[0][0] === 'Mix')
    ok('the playlist has its new name', s.done.open === 'Road trip' && s.done.rows.length === 6 && !s.done.dialog && saved.playlists[0].name === 'Road trip', [s.done.open, s.done.playlists])
    ok('it needs a name', s.none.dialog && s.none.playlists[0][0] === 'Road trip')
  },
  async backup() {
    const file = path.join(os.tmpdir(), `icetify-file-${process.pid}`), env = { ICETIFY_FILE: file }
    const a = await run('backup', 'tap Settings\nwait 500\ntap Export\nuntil toast Backup saved\nstate saved\ntap Restore\nwait 500\nstate same', { env })
    const v = JSON.parse(fs.readFileSync(file))
    ok('a backup holds favorites and playlists', a.s.saved.toast === 'Backup saved' && v.favorites.length === 20 && v.playlists[0].tracks.length === 6 && !('queue' in v), a.s.saved.toast)
    ok('restoring it twice adds nothing', a.s.same.toast.startsWith('Everything') && a.s.same.favorites.length === 20, a.s.same.toast)
    const b = await run('restore', 'tap Settings\nwait 500\ntap Restore\nwait 500\nstate a\nwait 600', { env, data: lib({ favorites: list(3, 'Else'), playlists: [] }) })
    ok('restoring adds to what is there', b.s.a.favorites.length === 23 && b.s.a.favorites[0] === 'Else 0' && b.s.a.playlists[0][1] === 6 && b.s.a.toast === 'Added 26 songs and 1 playlist' && b.saved.favorites.length === 23, [b.s.a.favorites.length, b.s.a.toast])
    fs.writeFileSync(file, 'something else')
    const c = await run('restorebad', 'tap Settings\nwait 500\ntap Restore\nwait 500\nstate a', { env })
    ok('another file is refused', c.s.a.toast.includes('not an Icetify backup') && c.s.a.favorites.length === 20, c.s.a.toast)
    fs.rmSync(file)
  },
  async newer() {
    const say = (tag, url = 'https://github.com/x/y/releases/tag/1') => ({ ICETIFY_LATEST: JSON.stringify({ tag_name: tag, html_url: url }) })
    const [a, b, c] = await Promise.all([run('newer', 'until newer 99.1.0\nwait 200\nstate a\ntap Update\nwait 100\ntap Settings\nwait 500\nstate b', { env: say('v99.1.0') }), run('newerold', 'wait 700\nstate a', { env: say('v0.1.0') }), run('newerodd', 'wait 700\nstate a', { env: say('v99.1.0', 'https://example.com/') })])
    ok('a new version is offered', a.s.a.newer === '99.1.0' && a.out.includes('opens https://github.com/x/y/releases/tag/1'), a.s.a.newer)
    ok('an old one and other pages are not', b.s.a.newer === null && c.s.a.newer === null, [b.s.a.newer, c.s.a.newer])
  },
  async even() {
    const { s, saved } = await run('even', `${play}state on\ntap Settings\nwait 500\ntap Even\nwait 100\nstate off\nwait 600`, { env: { ICETIFY_LOUD: '6.0206' } })
    ok('loud songs are turned down', Math.abs(s.on.gain - .5) < .001 && s.on.volume === 1 && s.off.gain === 1 && saved.even === false, [s.on.gain, s.off.gain])
  },
  async calm() {
    const { s } = await run('calm', `${play}tap OpenFull\nwait 300\nstate full\nkey Escape\nwait 400\nstate shut\ntap Logo\ntap Logo\ntap Logo\nwait 200\nstate xmas`, { env: { ICETIFY_CALM: '1' } })
    ok('works without animations', s.full.full && !s.shut.full && s.xmas.festive && s.xmas.toast.startsWith('Merry'))
  },
  async long() {
    const { s } = await run('long', `tap Go(Favorites)\nwait 900\nframes 100\nmove 600 400\nwheel 20000\nwait 100\nframes 30\nwait 900\nstate down\nwheel 99999\nwait 900\ntap Row(499)\nuntil loading false\nwait 600\nstate last\nframes 60\ntap Heart(Track { id: "Song0000499"\nwait 500\nstate minus`, { data: lib({ favorites: list(500) }) })
    ok('500 songs scroll', Math.abs(s.down.scroll - 20000) < 2 && s.down.hits < 80, [s.down.scroll, s.down.hits])
    ok('the last of 500 plays', s.last.index === 499 && s.last.playing)
    ok('and leaves the favorites', s.minus.favorites.length === 499 && s.minus.rows.length === 499)
  }
}
server.listen(0, '127.0.0.1', async () => {
  const names = process.argv.slice(2).length ? process.argv.slice(2) : Object.keys(groups)
  await Promise.all(names.map(async (n, i) => { await new Promise(r => setTimeout(r, i * 250)); try { await groups[n]() } catch (e) { ok(n + ' ran', false, String(e.stack).slice(0, 300)) } }))
  console.log(`${good} passed, ${bad} failed`)
  for (const d of fs.readdirSync(os.tmpdir())) if (d.startsWith('icetify-') && d.endsWith(`-${process.pid}`)) fs.rmSync(path.join(os.tmpdir(), d), { recursive: true, force: true })
  process.exit(bad ? 1 : 0)
})
