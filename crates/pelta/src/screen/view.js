const AGENTS = {
  claude: ['Claude Code', '#d97757'],
  codex: ['Codex', 'light-dark(#3941ff,#6681ff)'],
  grok: ['Grok', 'light-dark(#3f3f46,#d4d4d8)'],
  opencode: ['OpenCode', 'light-dark(#6b6660,#b7b1ac)'],
  antigravity: ['Antigravity', 'light-dark(#179f94,#2fa896)'],
};
const nameOf = (agent, model) => model || (agent ? own(AGENTS, agent)?.[0] || agent : T.me);
const PEOPLE = ['light-dark(#8347d8,#a97bf0)', 'light-dark(#0a86b8,#3fb2df)', 'light-dark(#c23f86,#e573ad)', 'light-dark(#8a6d00,#c9a62b)', 'light-dark(#c2410c,#f0935f)', 'light-dark(#0f8a5f,#4cc496)'];
const mates = () => [...new Set(D.projects.flatMap((project) => project.told.mates.map((mate) => mate.name)))].sort();
/** A name that came from another computer than before may be someone else, so it says so. */
const called = (person) => {
  const mate = D.projects.flatMap((project) => project.told.mates).find((one) => one.name === person);
  return mate && mate.known !== person ? T.elsewhere(mate.known) : person;
};
const isTogether = () => state.together && mates().length > 0;
const ownerOf = (task) => (isTogether() ? task.tone : task.model ? `${task.agent} ${task.model}` : task.agent);
const nameOfOwner = (owner) => nameOf(...(owner || '').split(/ (.*)/));
const PICTURES = new Map();
/** Where the picture of someone is, once it is here. */
function pictureOf(person) {
  const from = person ? D.projects.flatMap((project) => project.told.mates).find((mate) => mate.name === person && mate.face)?.face : D.face;
  if (!from) return null;
  if (!PICTURES.has(from)) {
    const picture = new Image();
    PICTURES.set(from, null);
    picture.onload = () => { PICTURES.set(from, { src: picture.src, color: clearest(picture) }); render(); };
    picture.src = `${key}/faces/${from}`;
  }
  return PICTURES.get(from);
}
/** The strongest colour of a picture. The average of one is mostly a grey brown, and much like that of the next. */
function clearest(picture) {
  const size = 24, canvas = Object.assign(document.createElement('canvas'), { width: size, height: size }), pen = canvas.getContext('2d');
  pen.drawImage(picture, 0, 0, size, size);
  const { data } = pen.getImageData(0, 0, size, size), hues = Array.from({ length: 12 }, () => ({ weight: 0, x: 0, y: 0 }));
  for (let i = 0; i < data.length; i += 4) {
    const [r, g, b] = [data[i] / 255, data[i + 1] / 255, data[i + 2] / 255], high = Math.max(r, g, b), wide = high - Math.min(r, g, b);
    if (wide < 0.15 || !data[i + 3]) continue;
    const hue = 60 * (high === r ? (g - b) / wide + 6 : high === g ? (b - r) / wide + 2 : (r - g) / wide + 4) % 360, one = hues[Math.floor(hue / 30)];
    one.weight += wide * wide;
    one.x += wide * wide * Math.cos(hue * Math.PI / 180);
    one.y += wide * wide * Math.sin(hue * Math.PI / 180);
  }
  const most = hues.reduce((a, b) => (b.weight > a.weight ? b : a));
  if (most.weight < size * size * 0.01) return null;
  const hue = Math.round(Math.atan2(most.y, most.x) * 180 / Math.PI);
  return `light-dark(oklch(from hsl(${hue} 80% 50%) .55 .15 h),oklch(from hsl(${hue} 80% 50%) .74 .13 h))`;
}
const colorOf = (tone) => {
  if (!tone?.startsWith('person ')) return own(AGENTS, tone || '')?.[1] || 'light-dark(#8a8a8a,#8f8f8f)';
  return tone === 'person ' ? 'var(--ink)' : pictureOf(tone.slice(7))?.color || PEOPLE[mates().indexOf(tone.slice(7)) % PEOPLE.length];
};
const TONES = { fail: 'var(--amber)', done: 'var(--green)', ship: 'var(--dim)', drop: 'var(--red)' };
const ICONS = {
  fail: 'M21 12a9 9 0 1 1-18 0a9 9 0 1 1 18 0M12 7.6v5.2M12 16.2v.01',
  done: 'M21 12a9 9 0 1 1-18 0a9 9 0 1 1 18 0M8.4 12.2l2.5 2.5 4.9-5',
  drop: 'M21 12a9 9 0 1 1-18 0a9 9 0 1 1 18 0M9 9l6 6M15 9l-6 6',
  ship: 'M8.6 14.8C9.2 9 13 4.3 20.4 3.6C19.7 11 15 14.8 9.2 15.4ZM8.8 11.3L5 11.8L7.6 8.3L11 7.8M12.7 15.2L12.2 19L15.7 16.4L16.2 13M7 16.5C5.2 17 4.4 18.5 4 20C5.5 19.6 7 18.8 7.5 17M15 9v.01',
  before: 'M14 6l-6 6 6 6',
  after: 'M10 6l6 6-6 6',
  back: 'M19 12H5M11 6l-6 6 6 6',
  shut: 'M6 6l12 12M18 6L6 18',
  gear: 'M10.2 5.3L10.4 2.9L13.6 2.9L13.8 5.3L15.4 6L17.3 4.5L19.5 6.7L18 8.6L18.7 10.2L21.1 10.4L21.1 13.6L18.7 13.8L18 15.4L19.5 17.3L17.3 19.5L15.4 18L13.8 18.7L13.6 21.1L10.4 21.1L10.2 18.7L8.6 18L6.7 19.5L4.5 17.3L6 15.4L5.3 13.8L2.9 13.6L2.9 10.4L5.3 10.2L6 8.6L4.5 6.7L6.7 4.5L8.6 6ZM15 12a3 3 0 1 1-6 0a3 3 0 1 1 6 0',
};
const SVG = 'http://www.w3.org/2000/svg';
const NOW_AT = 0.73, NOW_AT_NARROW = 0.9, NEXT = 48, NEXT_ROOM = 180;
const SHORTEST = 6;
const PROJECTS = 5, ROWS = 7, YEARS = 12, ENTRIES = 8;
const LANE = 28, BEND = 32;
const isNarrow = () => matchMedia('(max-width: 760px)').matches;
/** There is no room beside the timeline, so the panel is over all of the page. */
const isWhole = () => matchMedia('(max-width: 900px)').matches;
/** How far below its row a task's lane is. A phone writes a teammate's name above their line, and a branch of mine may be there too. */
const laneAt = (task) => task.lane * (task.works && isNarrow() ? 54 : LANE);
const STILL = 160;
const EDGE = 16;
const ABSENT = 0.35;
const HOME = { open: null, row: null, task: null, settings: false };

const $ = (id) => document.getElementById(id);
/** `end` is the time that stands where now does while the timeline has not been moved. `head` is the time the upright line was put on. `near` is the span before the year, which has no other time to show. */
const state = { ...HOME, span: TODAY, near: TODAY, end: null, head: null, by: 'project', together: true, who: null, all: false, unfolded: new Set(), hover: null };
let D = null, scene = null;

function h(tag, props, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(props || {})) {
    if (k.startsWith('on')) el.addEventListener(k.slice(2), v); else if (v !== undefined && v !== false) el.setAttribute(k, v);
  }
  el.append(...kids.filter((kid) => kid !== null && kid !== undefined && kid !== false));
  return el;
}
function s(tag, props) {
  const el = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(props)) el.setAttribute(k, v);
  return el;
}
function icon(name, color) {
  const el = s('svg', { viewBox: '0 0 24 24', 'aria-hidden': 'true', ...(color && { style: `color:${color}` }) });
  el.append(s('path', { d: ICONS[name] }));
  return el;
}
const nameOfPerson = (person) => called(person) || T.me;
function face(person) {
  const picture = pictureOf(person);
  return h('span', { class: 'face', style: `--own:${colorOf(`person ${person}`)}`, 'aria-hidden': 'true' }, picture ? h('img', { src: picture.src, alt: '' }) : [...(person || T.me)][0]);
}
const FACES = 2, MOST_SHOWN = 8;
const faces = (people) => h('span', { class: 'faces' }, ...people.slice(0, FACES).map(face), people.length > FACES && h('small', {}, people.length - FACES > 99 ? '99+' : `+${people.length - FACES}`));
const pill = (person, agents) => h('span', { class: `pill${person ? '' : ' mine'}`, title: nameOfPerson(person) }, face(person), agents.length > 0 && h('span', { class: 'logos' }, ...agents.map((agent) => h('span', {}, logo(agent)))));
/** What is drawn once and kept is drawn again when a picture came. */
const signOf = (...parts) => JSON.stringify([...parts, [...PICTURES.values()].filter(Boolean).length, isTogether()]);
const logo = (agent) => h('i', { class: `logo ${own(AGENTS, agent || '') ? agent : 'other'}`, 'aria-hidden': 'true' });
/** An element made once for each key and kept, so focus and movement last while the data changes. */
function keep(parent, items, make, fill) {
  const had = parent.kept || new Map(), now = new Map();
  let before = null;
  for (const item of items) {
    const el = had.get(item.key) || make(item);
    now.set(item.key, el);
    fill(el, item);
    const place = before ? before.nextSibling : parent.firstChild;
    if (el !== place) parent.insertBefore(el, place);
    before = el;
  }
  for (const [key, el] of had) if (!now.has(key)) el.remove();
  parent.kept = now;
}

const locale = KO ? 'ko' : 'en';
const words = (options) => { const format = new Intl.DateTimeFormat(locale, options); return (t) => format.format(t * 1000); };
const monthDay = words({ month: KO ? 'long' : 'short', day: 'numeric' });
const month = words({ month: 'short' });
const weekdayName = words({ weekday: 'short' });
const weekday = (t) => (KO ? `${new Date(t * 1000).getDate()}일 ${weekdayName(t)}` : `${weekdayName(t)} ${new Date(t * 1000).getDate()}`);
function clock(t) {
  const at = new Date(t * 1000);
  return `${at.getHours()}:${String(at.getMinutes()).padStart(2, '0')}`;
}
function moment(t) {
  const ago = Math.round((dayOf(scene.now) - dayOf(t)) / DAY);
  return ago > 1 ? `${weekday(t)} ${clock(t)}` : ago ? T.yesterday(clock(t)) : clock(t);
}
const isToday = (t) => dayOf(t) === dayOf(scene.now);
const when = (t) => (isToday(t) ? clock(t) : `${monthDay(t)} ${clock(t)}`);
const range = (a, b) => (b - a < MINUTE ? when(a) : dayOf(a) === dayOf(b) ? `${when(a)}–${clock(b)}` : `${when(a)}–${isToday(b) ? `${T.today} ` : ''}${when(b)}`);
function restFor(seconds) {
  const [size, unit] = seconds >= DAY ? [DAY, 'day'] : seconds >= HOUR ? [HOUR, 'hour'] : [MINUTE, 'minute'];
  return T.rest(Math.round(seconds / size), unit);
}

/** What this run of the screen answers to. It leaves the address once it is known to be right, and every tab finds it here. */
let key = location.hash.slice(1) || kept();
function kept() {
  try { return localStorage.pelta; } catch { return undefined; }
}
function keep() {
  try { localStorage.pelta = key; } catch { return; }
  history.replaceState(history.state, '', location.pathname);
}
let late;
function listen() {
  const events = new EventSource(`${key}/events`);
  events.onopen = () => { clearTimeout(late); late = undefined; $('gone').hidden = true; keep(); };
  events.onmessage = ({ data }) => {
    const before = D;
    D = JSON.parse(data);
    if (before && before.version !== D.version) return location.reload();
    render(before ? 320 : 0);
  };
  events.onerror = () => {
    events.close();
    late ??= setTimeout(() => { $('gone').textContent = T.gone; $('gone').hidden = false; }, D ? 8000 : 0);
    setTimeout(() => { key = kept() || key; listen(); }, 2000);
  };
}
async function post(action, body) {
  await fetch(`${key}/${action}`, { method: 'POST', body });
}

const isKept = (job) => job.state === 'later' || job.state === 'waiting';
const isBlocked = (job) => Boolean(job?.blocked) && (job.state === 'working' || job.state === 'yours');
const troubleOf = ({ job, pull }) => [isBlocked(job) && job.blocked, pull?.failed.length > 0 && T.checks(pull.failed.join(', ')), pull?.conflicts && T.conflict].filter(Boolean).join('\n');
const troublesOf = (works) => [...new Set(works.map(troubleOf).filter(Boolean))].join('\n');
/** Whether anything moved since the trouble there is. */
const isMoving = (task) => task.working || task.pull?.checked || (!isBlocked(task.job) && task.live && task.last > (task.pull?.failedAt || 0));
function statusOf(task) {
  const works = task.works || [task], has = (of) => works.some(of);
  if (has(isMoving)) return 'working';
  if (task.state !== 'open') return null;
  return has(troubleOf) ? 'issue' : has(({ pull }) => pull?.changes) ? 'changes' : has(({ pull }) => pull?.review) ? 'review' : has(({ pull }) => pull && !pull.draft) ? 'merge' : 'idle';
}
const isOnMe = (task, status) => (task.works || [task]).some((work) => (status === 'review' ? work.pull?.toMe : !work.person && (status === 'issue' ? troubleOf(work) : status === 'changes' && work.pull?.changes)));
/** Its pull request was closed or went in, which the agent's own records do not say. */
const isOver = (project, job) => Boolean(project.work?.tasks.some((task) => task.of === job.id && task.state !== 'open'));

function headline() {
  const now = Date.now() / 1000, recent = weekFrom(now), open = D.projects.flatMap((project) => tasksOf(project, now)).filter((task) => task.state === 'open' && task.last >= recent).sort((a, b) => b.last - a.last);
  for (const status of ['issue', 'changes', 'review']) {
    const task = open.find((one) => statusOf(one) === status && isOnMe(one, status));
    if (task) return { of: task.project.name, say: T[status], sub: (status === 'issue' && troubleOf(task).split('\n')[0]) || task.title };
  }
  if (D.projects.length) return { say: T.clear };
  return { say: T.connected, sub: T.first };
}

const endNow = (now) => (state.span === YEAR ? now : state.end ?? now);

function place() {
  const now = Date.now() / 1000, narrow = isNarrow();
  const week = groupsOf(D.projects, state.by, now), year = yearsOf(D.projects, state.by, now), isYear = state.span === YEAR;
  const scales = scalesOf(now, D.projects), scale = scales[state.span], left = scale(endNow(now)) - 1, right = left + 1 / nowAt(narrow);
  const isNear = (task) => task.end >= weekFrom(now) || (scale(task.end) > left && scale(task.start) < right), has = (row) => row.tasks.some(isNear);
  const laneOf = (row) => (isYear ? 0 : Math.max(0, ...row.branches.filter(isNear).map(laneAt)) + (row.isFolded ? LANE : 0));
  const groups = (isYear ? year : week.map((group) => ({ ...group, rows: group.rows.filter(has), whole: group.whole.filter(has) }))).filter((group) => group.rows.length);
  // The year is drawn from commits, which name the agent and not its model.
  const agent = isYear && state.by === 'agent' && state.open?.split(' ')[0];
  const opened = state.open && (groups.find((group) => group.key === state.open) || (agent && groups.find((group) => group.key === agent)) || [...week, ...year].find((group) => group.key === state.open));
  if (state.open && !opened) state.open = null;
  const at = new Map(), labels = [], boxes = [];
  const lineUp = narrow ? 24 : 0;
  const put = (group, row, y, two) => {
    row.later = row.tasks[0].project?.told.work.find((job) => job.after && isKept(job) && row.tasks.some((task) => task.of === job.after))?.goal;
    at.set(row.key, { y: y + lineUp, o: 1 });
    const beside = row.branches.filter((task) => task.works), tight = beside.length > 0 || row.isFolded;
    labels.push({ key: row.key, row, group, two: two && !tight, tight });
    at.set(`label ${row.key}`, { y, o: 1 });
    for (const task of beside) {
      const key = `${row.key} ${task.lane}`;
      labels.push({ key, row, group, task, tight });
      at.set(`label ${key}`, { y: y + laneAt(task), o: 1 });
    }
    if (row.isFolded) {
      const key = `${row.key} rest`;
      labels.push({ key, row, group, isRest: true, tight });
      at.set(`label ${key}`, { y: y + Math.max(0, ...beside.map(laneAt)) + (lineUp ? LANE + 16 : LANE), o: 1 });
    }
  };
  let height = 0, hidden = 0;
  if (opened) {
    const rows = groups.includes(opened) ? groups.find((group) => group === opened).rows : [], gap = rows.length > ROWS && !narrow ? 40 : 64;
    let y = 52;
    const shown = state.all ? rows : fitting(rows);
    for (const row of shown) { put(opened, row, y, !isYear && gap === 64); y += gap + laneOf(row); }
    hidden = rows.length - fitting(rows).length;
    height = y - gap + 52 + lineUp;
  } else if (isYear) {
    const gap = narrow ? 56 : 36;
    groups.slice(0, state.all ? undefined : YEARS).forEach((group, i) => { put(group, group.rows[0], 20 + i * gap, false); height = 20 + i * gap + 28 + lineUp; });
    hidden = Math.max(0, groups.length - YEARS);
  } else {
    const gap = narrow ? 56 : 32;
    for (const group of groups.slice(0, state.all ? undefined : PROJECTS)) {
      const rows = fitting(group.by === 'agent' ? group.whole : group.rows);
      let y = 52;
      for (const row of rows) { put(group, row, height + y, false); y += gap + laneOf(row); }
      const tall = y - gap + 28 + lineUp;
      boxes.push({ key: group.key, group, tall });
      at.set(`box ${group.key}`, { y: height, o: 1 });
      height += tall + 24;
    }
    hidden = Math.max(0, groups.length - PROJECTS);
  }
  at.set('more', { y: height, o: hidden ? 1 : 0 });
  at.set('end', { y: height + (hidden ? 40 : 0), o: 1 });
  return { now, narrow, opened, at, labels, boxes, hidden, scales, empty: !groups.length };
}

const seen = { at: new Map(), labels: new Map(), boxes: new Map(), span: TODAY, end: null, covered: 0 };
let course = null, frame = 0;

function move(ms) {
  const from = new Map(), to = new Map(scene.at);
  for (const [key, it] of seen.at) {
    if (it.o < 0.01 && !to.has(key)) continue;
    from.set(key, it);
    if (!to.has(key)) to.set(key, { y: it.y, o: 0 });
  }
  for (const [key, it] of to) if (!from.has(key)) from.set(key, seen.at.size ? { y: it.y, o: 0 } : it);
  for (const label of scene.labels) seen.labels.set(label.key, label);
  for (const box of scene.boxes) seen.boxes.set(box.key, box);
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  course = { from, to, span: [seen.span, state.span], end: [seen.end ?? scene.now, endNow(scene.now)], covered: [seen.covered, $('side').hidden || isWhole() ? 0 : $('side').offsetWidth + 24], start: performance.now(), ms: still ? 0 : ms };
  cancelAnimationFrame(frame);
  step(performance.now());
}
function step(time) {
  const done = course.ms ? clamp((time - course.start) / course.ms, 0, 1) : 1, k = 1 - (1 - done) ** 4;
  for (const [key, to] of course.to) {
    const from = course.from.get(key);
    seen.at.set(key, { y: mix(from.y, to.y, k), o: mix(from.o, to.o, k) });
  }
  seen.span = mix(...course.span, k);
  seen.end = mix(...course.end, k);
  seen.covered = mix(...course.covered, k);
  if (done === 1) {
    for (const key of seen.at.keys()) if (!scene.at.has(key)) seen.at.delete(key);
    for (const [kept, prefix] of [[seen.labels, 'label '], [seen.boxes, 'box ']]) for (const key of kept.keys()) if (!seen.at.has(prefix + key)) kept.delete(key);
  }
  draw();
  if (done < 1) frame = requestAnimationFrame(step);
}

/** Asked for thousands of times a frame, and only another size of the window changes it. */
let measured = 0;
/** What the panel leaves of the timeline. */
const widthOf = () => measured - seen.covered;
const nowAt = (narrow) => (narrow ? NOW_AT_NARROW : NOW_AT);
const reach = () => measured * nowAt(scene.narrow);
/** The timeline keeps its scale beside the panel. It is moved along only as far as now, and the word after it, need to stay in sight. */
const nowX = () => reach() - Math.max(0, seen.covered - Math.max(0, measured - reach() - NEXT_ROOM));
function scaled(t, span = seen.span) {
  const i = Math.min(Math.floor(span), YEAR - 1);
  return mix(scene.scales[i](t), scene.scales[i + 1](t), span - i);
}
let origin = {};
function X(t) {
  if (origin.scene !== scene || origin.end !== seen.end || origin.span !== seen.span || origin.wide !== widthOf()) origin = { scene, end: seen.end, span: seen.span, wide: widthOf(), x: nowX(), reach: reach(), along: scaled(seen.end) };
  return origin.x + origin.reach * (scaled(t) - origin.along);
}

function timeOf(value, span) {
  let low = farFrom(scene.now), high = scene.now;
  for (let i = 0; i < 32; i++) {
    const middle = (low + high) / 2;
    if (scaled(middle, span) < value) low = middle; else high = middle;
  }
  return high;
}
const timeAt = (x) => timeOf(scaled(seen.end) + (x - nowX()) / reach());
function endFor(t, x, span = seen.span) {
  const least = scaled(farFrom(scene.now), span) + nowX() / reach(), value = scaled(t, span) + (nowX() - x) / reach();
  return value >= 1 || least >= 1 ? null : timeOf(Math.max(value, least), span);
}
const roomFor = (px) => clamp((widthOf() - X(scene.now) - px) / 24, 0, 1);

/** On a phone the name of the next task is where a branch that is over would bend to. */
const depthOf = (task) => (!task.branch || (task.isUnderName && scene.narrow) ? 0 : task.works ? laneAt(task) : LANE * clamp((Math.min(X(task.end), widthOf() + BEND) - X(task.start) - BEND * 2.5) / 8, 0, 1));

function marksOf(row) {
  const rank = { ship: 3, drop: 2, fail: 1, done: 0 }, kept = [];
  const all = row.tasks.flatMap((task) => task.marks.map((mark) => ({ ...mark, task, x: X(mark.at), deep: mark.kind === 'drop' || mark.kind === 'fail' ? depthOf(task) : 0, with: [] })));
  for (const mark of all.sort((a, b) => rank[b.kind] - rank[a.kind] || b.at - a.at)) {
    if (mark.x < -8 || mark.x > widthOf() + 8) continue;
    const near = kept.find((other) => Math.abs(other.x - mark.x) < 26 && Math.abs(other.deep - mark.deep) < 12);
    if (near) near.with.push(mark); else kept.push(mark);
  }
  return kept;
}

function pathsOf(row, y) {
  const paths = [], wide = widthOf();
  const push = (d, span, of, extra) => paths.push({ key: `${row.key} ${paths.length}`, d, span, of, row, ...extra });
  const across = (from, to, of, depth, rest, least = SHORTEST) => {
    const right = X(to), left = rest ? X(from) + 6 : Math.min(X(from), right - least);
    if (right < -60 || left > wide + 60 || (rest && right - left < 0)) return;
    push(`M${Math.max(left, -60)} ${y + depth}H${rest ? right - 3 : right}`, [from, to], of, { rest });
  };
  for (const { from, to, of, rest } of row.line) if (rest || to > from) across(from, to, of, 0, rest); else if (!row.branches.some((task) => task.start === from || task.end === from)) across(from, to, of, 0);
  for (const task of row.branches) {
    const depth = depthOf(task), own = [task.start, task.end], low = y + depth, start = X(task.start), end = X(task.end), comesBack = task.state === 'merged', k = task.works ? clamp((end - start) / BEND / 2.5, 0, 1) : depth / LANE;
    if (end < -60 || start > wide + 60) continue;
    const inner = start + BEND * k, outer = comesBack ? end - BEND * k : end;
    if (depth) push(`M${start} ${y}C${(start + inner) / 2} ${y} ${(start + inner) / 2} ${low} ${inner} ${low}`, own, task);
    if (depth && comesBack) push(`M${outer} ${low}C${(outer + end) / 2} ${low} ${(outer + end) / 2} ${y} ${end} ${y}`, own, task);
    const within = (x) => clamp(x, Math.max(inner, -60), Math.min(outer, wide + 60));
    task.parts.forEach(([from, to], i) => {
      const left = within(X(from)), right = within(Math.max(X(to), X(from) + 3));
      const before = i ? within(X(task.parts[i - 1][1])) : null;
      if (depth && i && left - before > 8) push(`M${before + 6} ${low}H${left - 3}`, own, task, { rest: true });
      if (right > left || i === 0) push(`M${left} ${low}H${Math.max(right, left + 1)}`, own, task);
    });
    const last = within(X(task.parts.at(-1)[1]));
    if (depth && outer - last > 8 && (task.state === 'open' || comesBack)) push(`M${last + 6} ${low}H${outer - 3}`, own, task, { rest: true });
  }
  return paths;
}

const isAhead = (task) => task.live || task.state === 'open';
function fitting(rows) {
  const waits = new Set(rows.filter((row) => !row.year && row.tasks.some(isAhead)));
  let room = ROWS - waits.size;
  return rows.filter((row) => waits.has(row) || room-- > 0);
}

function headsOf(row) {
  if (row.year) return [];
  const heads = [], rank = (task) => (statusOf(task) === 'issue' ? 0 : task.live ? 1 : 2);
  // A branch without room for its bends is on its line, and only one word fits there.
  for (const task of row.tasks.filter(isAhead).sort((a, b) => rank(a) - rank(b))) {
    const depth = depthOf(task);
    if (!heads.some((head) => Math.abs(head.depth - depth) < 12)) heads.push({ key: `${row.key} ${task.branch ? task.lane : 0}`, row, task, depth, wait: statusOf(task) });
  }
  if (row.later && !heads.some((head) => !head.depth)) heads.push({ key: `${row.key} later`, row, depth: 0, wait: 'later' });
  return heads;
}

function draw() {
  const nowLine = Math.min(X(scene.now), widthOf());
  const at = seen.at, rows = [...seen.labels.values()].filter((label) => label.key === label.row.key).map((label) => label.row).filter((row) => at.has(row.key));
  const lit = state.hover?.row, dim = (row) => (lit && row.key !== lit ? 0.5 : 1);
  const isOf = (one) => !state.who || !isTogether() || one.people.includes(state.who);

  keep($('svg'), rows.flatMap((row) => pathsOf(row, at.get(row.key).y)), () => s('path', {}), (el, path) => {
    el.setAttribute('d', path.d);
    el.setAttribute('class', [path.rest && 'rest', path.of.tone === 'person ' && 'mine'].filter(Boolean).join(' '));
    el.style.stroke = isUnder(...path.span) && isOf(path.of) ? colorOf(path.of.tone) : 'var(--rest)';
    el.style.opacity = at.get(path.row.key).o * dim(path.row);
  });
  keep($('marks'), rows.flatMap((row) => marksOf(row).map((mark) => ({ ...mark, row, key: `${mark.task.id} ${mark.kind} ${mark.at}` }))), (mark) => h('div', { class: 'mark' }, icon(mark.kind, TONES[mark.kind])), (el, mark) => {
    const { y, o } = at.get(mark.row.key);
    el.className = `mark${mark.with.length && mark.kind !== 'ship' ? ' many' : ''}`;
    el.style.cssText = `left:${mark.x}px;top:${y + mark.deep}px;opacity:${o};color:${isUnder(mark.task.start, mark.task.end) && isOf(mark.task) ? TONES[mark.kind] : 'var(--rest)'}`;
    el.firstChild.style.cssText = `opacity:${dim(mark.row)}`;
  });
  const heads = rows.flatMap(headsOf);
  keep($('heads'), heads, () => h('div', {}, h('i'), h('b'), h('button', { class: 'cut', tabindex: -1 })), (el, { row, task, depth, wait }) => {
    const { y, o } = at.get(row.key);
    el.className = !task ? 'later' : task.live ? 'live' : 'idle';
    el.style.cssText = `left:${nowLine}px;top:${y + depth}px;opacity:${o * dim(row) * roomFor(0)};--own:${task && isUnder(task.start, task.end) && isOf(task) ? colorOf(task.tone) : 'var(--rest)'}`;
    el.children[1].hidden = !task || !wait || scene.narrow;
    el.lastChild.style.cssText = `opacity:${roomFor(NEXT + 40) * (!task || isOf(task) ? 1 : ABSENT)};max-width:${widthOf() - nowLine - NEXT - 8}px`;
    el.lastChild.className = `cut ${wait}${task && isOnMe(task, wait) ? ' mine' : ''}`;
    el.lastChild.dataset.row = row.key;
    el.lastChild.dataset.task = task?.id ?? '';
    el.lastChild.dataset.label = task?.works && task.branch ? `${row.key} ${task.lane}` : row.key;
    el.lastChild.hidden = !wait || !roomFor(NEXT + 40);
    el.lastChild.textContent = wait === 'later' ? row.later : own(T.waits, wait) || '';
  });

  keep($('boxes'), [...seen.boxes.values()], (box) => h('button', { class: 'box', 'data-key': box.key }, h('span', { class: 'name cut' })), (el, box) => {
    const { y, o } = at.get(`box ${box.key}`);
    el.style.cssText = `top:${y}px;height:${box.tall}px;opacity:${o}`;
    el.firstChild.style.opacity = isThere(box.group.project) ? 1 : ABSENT;
    el.firstChild.textContent = titleOf(box.group);
    el.inert = !scene.at.has(`box ${box.key}`);
  });
  keep($('names'), [...seen.labels.values()], (label) => h('button', { class: 'row', 'data-key': label.key }), (el, label) => {
    const { y, o } = at.get(`label ${label.key}`), { row } = label, task = label.task || chief(row);
    el.style.cssText = `top:${y}px;opacity:${o * dim(row) * (label.isRest || (label.task ? isOf(task) : row.tasks.some(isOf)) ? 1 : ABSENT) * (isThere(task.project) ? 1 : ABSENT)}`;
    el.className = `row${label.isRest ? ' rest' : ''}${label.tight ? ' tight' : ''}${(label.task ? task.live : row.tasks.some((one) => one.live)) && !row.year ? ' live' : ''}${row.year ? ' year' : ''}`;
    el.inert = !scene.at.has(`label ${label.key}`);
    el.setAttribute('aria-pressed', String(Boolean(scene.opened) && state.row === row.key && (state.task ?? row.key) === label.key));
    const text = labelOf(label), sign = signOf(task.agent, text);
    if (el.sign === sign) return;
    el.sign = sign;
    el.replaceChildren(h('span', { class: 'who' }, text.logo && logo(task.agent), h('span', { class: 'cut' }, text.who)),
      h('span', { class: 'what' }, h('span', { class: 'title' }, h('span', { class: 'cut' }, text.title), text.wait && h('span', { class: text.wait }, T.waits[text.wait])), text.more && h('small', {}, text.more)),
      ...(text.people ? [faces(text.people)] : []));
    el.title = row.year || label.isRest ? '' : [task.title, text.people && namesOf(text.people)].filter(Boolean).join('\n');
  });
  $('now').style.cssText = `left:${nowLine}px;opacity:${roomFor(0)}`;
  $('head').hidden = !state.head || state.span === YEAR;
  if (state.head) $('head').style.cssText = `left:${X(state.head)}px;opacity:${isSeen(X(state.head)) ? 1 : 0}`;
  $('svg').style.clipPath = `inset(-400px ${seen.covered}px -400px 0)`;
  $('time').classList.toggle('year', state.span === YEAR);
  $('area').style.height = `${at.get('end').y}px`;
  $('more').style.cssText = `top:${at.get('more').y}px;opacity:${at.get('more').o}`;
  axis(heads.some((head) => head.wait && scene.at.has(head.row.key)));
}

const canMove = () => state.span !== YEAR;
const isPointing = () => state.head && state.span !== YEAR;
const isUnder = (from, to) => !isPointing() || (from <= state.head && state.head <= to);
const isThere = (project) => !isPointing() || !project || project.work.hours.some(([hour]) => hour * HOUR <= state.head);
const isSeen = (x) => x >= -1 && x <= widthOf() + 1;
const isCurrent = (task) => task.live || task.state === 'open';
/** What the row is named after: what is on its line now, mine before others'. */
const chief = (row) => row.tasks.find((task) => task.works && !task.branch) || row.tasks.find((task) => !task.person && isCurrent(task)) || row.tasks[0];
const NAMES = 5;
/** A face says who I am, so only the others are named beside it. */
const namesOf = (all, people = all.filter(Boolean)) => people.length > 0 && T.people(people.slice(0, NAMES).map(nameOfPerson).join(', '), Math.max(0, people.length - NAMES));
const titleOf = (group) => group.project?.name || (isTogether() ? called(group.owner.slice(7)) || T.me : nameOfOwner(group.owner));
function labelOf({ row, group, two, task: beside, isRest }) {
  if (isRest) return { title: row.left ? T.fold(row.left) : T.less };
  const task = beside || chief(row), isByTask = isTogether() && group.by === 'project';
  if (row.year) {
    const title = row.since ? T.since(monthDay(row.since)) : T.until(monthDay(row.last));
    if (scene.opened) return { logo: true, who: nameOf(task.agent), title };
    return { logo: group.by === 'agent', who: titleOf(group), title };
  }
  const byAgent = group.by === 'agent';
  const label = { logo: !byAgent && !isByTask, who: beside ? '' : byAgent && !scene.opened ? task.project.name : task.topic || nameOf(task.agent, task.model), title: task.title };
  if (isByTask) label.people = task.works ? task.people : [];
  // A phone has no room after now.
  const wait = scene.narrow && statusOf(task);
  if (wait && (wait === 'issue' || isOnMe(task, wait))) label.wait = wait;
  if (two) label.more = [T.tasks(row.tasks.length), own(T.work, task.state)].filter(Boolean).join(', ');
  return label;
}

function axis(hasNext) {
  const labels = [], wide = widthOf(), end = Math.min(X(scene.now), Math.max(nowX(), wide - 48));
  const add = (span, t, text, more) => {
    const o = clamp(1 - Math.abs(seen.span - span) * 2, 0, 1) * (more?.o ?? 1);
    if (o > 0) labels.push({ key: `${span} ${text} ${Math.round(t)}`, x: X(t), text, span, ...more, o });
  };
  const midnight = dayOf(scene.now), from = timeAt(0), edge = Math.round(from / (10 * MINUTE)) * 10 * MINUTE;
  const days = [], night = nightOf(scene.now, D.projects);
  for (let day = dayOf(from); day < timeAt(wide); day = dayOf(day, 1)) days.push(day);
  // The evening shows its hours only once the timeline is moved: before that, it is what leads up to today.
  const moved = clamp((1 - scaled(seen.end)) * 4, 0, 1);
  add(TODAY, from, moment(edge), { key: 'edge', x: 0, start: true });
  if (night) add(TODAY, night, T.night);
  for (const day of days) if (day < midnight) add(TODAY, day, weekday(day));
  for (const day of days) {
    for (let hour = 3; hour < 24; hour += 3) {
      const t = dayOf(day, 0, hour);
      if (t < scene.now) add(TODAY, t, clock(t), { o: t < midnight && t > todayFrom(scene.now) ? moved : 1 });
    }
  }
  for (const day of days) {
    for (const span of [1, 2]) add(span, dayOf(day, 0, 12), weekday(day));
    if (new Date(day * 1000).getDay() === 1) add(MONTH, day, monthDay(day));
  }
  const first = new Date(yearFrom(scene.now) * 1000);
  for (let i = 0; i < 12; i++) {
    const start = new Date(first.getFullYear(), first.getMonth() + i, 1) / 1000, until = new Date(first.getFullYear(), first.getMonth() + i + 1, 1) / 1000;
    add(YEAR, (start + until) / 2, month(start));
  }
  const kept = [], head = state.head && state.span !== YEAR && isSeen(X(state.head)) ? clamp(X(state.head), 44, wide - 44) : null;
  for (const label of labels) {
    if (head !== null && Math.abs(label.x + (label.start ? label.text.length * 4 : 0) - head) < 48 + label.text.length * 4) continue;
    const half = 4 + label.text.length * 4, left = label.start ? label.x : label.x - half, right = label.start ? label.x + half * 2 : label.x + half;
    if (left < -1 || right > end - 48 || kept.some((other) => other.span === label.span && other.right > left - 8 && other.left < right + 8)) continue;
    kept.push({ ...label, left, right });
  }
  if (head !== null) kept.push({ key: 'head', x: head, text: moment(state.head), o: 1, head: true });
  if (head === null || end - head > 96) kept.push({ key: 'now', x: end, text: X(scene.now) > wide ? T.toNow : T.now(clock(scene.now)), o: 1, now: true });
  if (!scene.narrow) kept.push({ key: 'next', x: end + NEXT, text: T.next, o: hasNext ? roomFor(NEXT + 40) : 0, start: true });
  keep($('axis'), kept, () => h('span'), (el, label) => {
    el.className = label.now ? 'now' : label.head ? 'at' : '';
    el.textContent = label.text;
    el.style.cssText = `left:${label.x}px;opacity:${label.o};transform:translateX(${label.start ? 0 : -50}%)`;
  });
}

/** What was done for some tasks, or in all of a project when none are named. */
function logOf(group, tasks) {
  if (state.span === YEAR) {
    const weeks = D.projects.filter((project) => !group.project || project === group.project).flatMap((project) => (project.work?.weeks || []).map((week) => ({ project, week })));
    if (!group.project) return [];
    return weeks.map(({ week: [at, title, n] }) => ({ key: `week ${at}`, at, agent: group.rows[0].tasks[0].agent, plain: true, text: title + (n > 1 ? T.others(n - 1) : '') }));
  }
  const of = tasks && new Set(tasks.flatMap((task) => task.works || [task]).map((task) => task.id));
  const entries = [], said = new Set();
  for (const project of D.projects) {
    if (group.project && project !== group.project) continue;
    const name = group.project ? null : project.name;
    const isIts = (task, id, person) => (isTogether() || !person) && (group.project || ownerOf({ ...task, tone: `person ${person || ''}` }) === group.owner) && (!of || of.has(id));
    project.work?.log.forEach((entry, i) => {
      const task = project.work.tasks[entry.task], id = `${project.folder}|${entry.task}`;
      // One piece of work is often committed under the same words again and again.
      if (!isIts(task, id, entry.person) || said.has(`${id} ${entry.title}`)) return;
      said.add(`${id} ${entry.title}`);
      entries.push({ key: `${project.folder} ${i} ${entry.at}`, at: entry.at, agent: entry.agent, model: entry.agent && task.model, person: entry.person, name, icon: { merged: 'done', dropped: 'drop' }[entry.state], text: entry.title });
    });
    (project.work?.releases || []).forEach((release) => {
      const task = project.work.tasks[release.task], id = `${project.folder}|${release.task}`;
      if (task && isIts(task, id, task.person)) entries.push({ key: `${project.folder} ${release.name}`, at: release.at, agent: task.agent, model: task.model, person: task.person, name, icon: 'ship', text: T.release(release.name) });
    });
  }
  return entries.sort((a, b) => b.at - a.at);
}

const byline = ({ agent, model, person }) => (isTogether() || person ? h('span', { title: nameOfPerson(person || '') }, face(person || '')) : h('span', { title: nameOf(agent, model) }, logo(agent)));
const unfolded = new Set();
/** An older day is said once, where it begins. */
function list(place, rest, key, all, most) {
  const isWhole = state.unfolded.has(key), entries = isWhole ? all : all.slice(0, most);
  const dayAt = (i) => (isToday(entries[i].at) ? clock(entries[i].at) : monthDay(entries[i].at));
  keep(place, entries.map((entry, i) => ({ ...entry, day: i && dayAt(i) === dayAt(i - 1) ? '' : dayAt(i), isFirst: i > 0 && dayOf(entry.at) !== dayOf(entries[i - 1].at) })), (entry) => h(entry.kind ? 'div' : 'button', { class: 'entry', 'data-key': entry.key }), (el, entry) => {
    const sign = signOf(entry);
    if (el.sign === sign) return;
    el.sign = sign;
    el.classList.toggle('first', entry.isFirst);
    const mark = entry.kind ? h('span', { class: 'kind' }, own(T.kinds, entry.kind) || '') : entry.icon ? icon(entry.icon, TONES[entry.icon]) : !entry.plain && h('i', { class: 'bullet' });
    el.replaceChildren(h('span', { class: 'when', title: when(entry.at) }, entry.day), byline(entry),
      h('span', { class: 'what' }, mark, h('span', { class: `text${entry.kind || unfolded.has(entry.key) ? ' whole' : ''}` }, entry.text), entry.name && h('small', {}, entry.name)));
  });
  rest.hidden = all.length <= most;
  rest.dataset.key = key;
  rest.textContent = isWhole ? T.less : T.more(all.length - most);
}
function log() {
  const group = scene.opened, entries = group && !state.settings ? logOf(group) : [];
  $('log').hidden = !entries.length;
  $('log-name').textContent = T.log;
  list($('entries'), $('rest'), `${group?.key} log`, entries, ENTRIES);
}

const NOTES = 5;
function notes() {
  const project = scene.opened?.project, some = project && !state.settings && state.span !== YEAR ? [...project.told.notes, ...(isTogether() ? project.told.mates.flatMap((mate) => mate.notes.map((note) => ({ ...note, person: mate.name }))) : [])].sort((a, b) => b.at - a.at) : [];
  $('notes').hidden = !some.length;
  $('notes-name').textContent = T.learned;
  list($('lessons'), $('notes-rest'), `${project?.folder} notes`, some.map((note) => ({ ...note, key: note.id, text: note.line })), NOTES);
}

const isTold = (job) => job?.state === 'working' || job?.state === 'yours';
const FILES = 4;
const pathOf = (file) => file.split('/').slice(-2).join('/');
const toldOf = (job, title) => [job.goal !== title && h('p', { class: 'goal' }, job.goal), job.blocked && h('p', { class: 'issue' }, job.blocked), job.said && h('p', {}, job.said),
  job.files.length > 0 && h('p', { class: 'fine', title: job.files.join('\n') }, job.files.slice(0, FILES).map(pathOf).join(', ') + (job.files.length > FILES ? T.others(job.files.length - FILES) : '')), job.check && h('p', { class: 'fine' }, h('code', {}, job.check.command), ` ${job.check.passed ? T.passed : T.failed}`)].filter(Boolean);
/** What is known of the task that was pressed, beside the timeline. */
function side() {
  const label = scene.opened && state.row && scene.labels.find(({ key }) => key === (state.task ?? state.row));
  $('side').hidden = !label;
  $('page').classList.toggle('split', Boolean(label));
  if (!label) return;
  const { row, key } = label, task = label.task || chief(row), { works, people, title } = task, status = isCurrent(task) && statusOf(task), parts = [];
  $('shut').replaceChildren(icon(isWhole() ? 'back' : 'shut'));
  $('title').textContent = title;
  $('status').textContent = own(T.waits, status) || own(T.work, task.state) || '';
  $('status').className = status === 'issue' ? 'issue' : '';
  $('trouble').textContent = works ? troublesOf(works.map(({ pull }) => ({ pull }))) : '';
  if (works) {
    const isAll = people.length <= MOST_SHOWN + 1 || state.unfolded.has(`${key} people`);
    for (const person of isAll ? people : people.slice(0, MOST_SHOWN)) {
      const some = works.filter((work) => (work.person || '') === person);
      parts.push({ key: `${key} ${person}`, title, person, agents: [...new Set(some.flatMap((work) => work.agents))], status: people.length > 1 && statusOf({ state: 'open', works: some }), jobs: some.map((work) => work.job).filter(isTold) });
    }
    if (people.length > MOST_SHOWN + 1) parts.push({ key: `${key} people`, more: isAll ? T.less : T.more(people.length - MOST_SHOWN) });
  } else parts.push(...row.tasks.filter((one) => isTold(one.job)).map(({ job }) => ({ key: job.id, title, jobs: [job] })));
  keep($('handoff'), parts, () => h('div', {}), (el, part) => {
    const sign = signOf(part);
    if (el.sign === sign) return;
    el.sign = sign;
    if (part.more) return el.replaceChildren(h('button', { class: 'more', 'data-key': part.key }, part.more));
    el.replaceChildren(...[part.agents && h('p', { class: 'by' }, pill(part.person, part.agents), part.status && h('span', {}, T.waits[part.status])), ...part.jobs.flatMap((job) => toldOf(job, title))].filter(Boolean));
  });
  list($('its-log'), $('its-rest'), `${key} log`, logOf(scene.opened, works ? [task] : row.tasks), ENTRIES);
}

/** Of many, those who moved last. */
function shownOf(names) {
  const most = scene.narrow ? 5 : MOST_SHOWN;
  if (names.length <= most) return names;
  const last = new Map();
  for (const mate of D.projects.flatMap((project) => project.told.mates)) last.set(mate.name, Math.max(last.get(mate.name) || 0, ...mate.work.map((job) => job.at)));
  const latest = new Set([...names].sort((a, b) => last.get(b) - last.get(a)).slice(0, most));
  return names.filter((name) => latest.has(name) || name === state.who);
}
function header() {
  const top = state.settings ? { say: T.settings } : scene.opened ? { say: titleOf(scene.opened) } : headline();
  $('say').replaceChildren(...[top.of && h('span', {}, top.of), top.say].filter(Boolean));
  $('sub').hidden = !top.sub;
  $('sub').textContent = $('sub').title = top.sub || '';
  $('back').hidden = !state.settings && !scene.opened;
  $('gear').style.visibility = state.settings ? 'hidden' : '';
  $('bys').style.visibility = scene.opened ? 'hidden' : '';
  document.querySelector('.tabs').style.visibility = state.settings ? 'hidden' : '';
  const some = scene.opened?.project ? scene.opened.project.told.mates.map((mate) => mate.name) : mates(), shown = shownOf(some);
  $('team').hidden = !some.length;
  $('together').setAttribute('aria-checked', String(state.together));
  $('together').textContent = T.together;
  keep($('mates'), state.together ? shown.map((name) => ({ key: name })) : [], ({ key }) => h('button', { 'data-key': key, title: called(key), 'aria-label': called(key) }), (el, { key }) => { el.replaceChildren(face(key)); el.setAttribute('aria-pressed', String(key === state.who)); });
  $('mates').dataset.more = shown.length < some.length ? `+${some.length - shown.length}` : '';
  $('mates').classList.toggle('one', Boolean(state.who));
  keep($('bys'), ['project', 'agent'].map((key) => ({ key, name: T.by[key === 'agent' && isTogether() ? 'person' : key] })), ({ key, name }) => h('button', { 'data-key': key, 'data-name': name }, name), (el, { key, name }) => { el.textContent = el.dataset.name = name; el.setAttribute('aria-pressed', String(key === state.by)); });
  $('span').value = state.span;
  const still = state.span === YEAR;
  $('before').disabled = still || scaled(endNow(scene.now), state.span) <= scaled(farFrom(scene.now), state.span) + nowX() / reach() + 0.001;
  $('after').disabled = still || !state.end;
  $('today').disabled = still || !(state.end || state.head);
}

function render(ms = 0) {
  if (!D) return;
  scene = place();
  header();
  notes();
  $('time').hidden = state.settings || !D.projects.length;
  $('settings').hidden = !state.settings;
  if (state.settings) return panel();
  measured = $('axis').clientWidth;
  $('none').hidden = !scene.empty && !(scene.opened && !scene.labels.length);
  $('none').textContent = T.nothing;
  $('more').hidden = !scene.hidden;
  $('more').textContent = state.all ? T.less : T.more(scene.hidden);
  log();
  side();
  move(ms);
}

function panel() {
  const sign = JSON.stringify(D.links);
  if ($('settings').sign === sign) return;
  $('settings').sign = sign;
  const rows = [h('h2', {}, T.agents)];
  for (const [agent, link] of Object.entries(D.links || {})) {
    if (link === 'not installed') continue;
    const on = link === 'connected';
    rows.push(h('div', { class: 'setting' }, h('span', {}, T.hooks(nameOf(agent))), h('span', {}, on ? T.on : T.off),
      h('button', { class: 'act', onclick: () => post(on ? 'disconnect' : 'connect', agent) }, on ? T.disconnect : T.connect)));
  }
  $('settings').replaceChildren(...rows);
}

const rowKey = (el) => scene.labels.find(({ key }) => key === el?.dataset.key)?.row.key;
function hoverAt(event) {
  const box = $('lines').getBoundingClientRect(), x = event.clientX - box.left, y = event.clientY - box.top;
  const label = event.target.closest?.('.row');
  if (label) return { row: rowKey(label) };
  if (x < 0) return null;
  for (const label of scene.labels.filter((one) => one.key === one.row.key)) {
    const { row } = label, far = y - seen.at.get(row.key).y;
    if (far < -14 || far > Math.max(LANE, ...row.branches.map(laneAt)) + 14) continue;
    const mark = marksOf(row).find((one) => Math.abs(one.x - x) <= 13 && Math.abs(one.deep - far) <= 14);
    if (mark) return { row: row.key, x: mark.x, y, task: mark.task, text: wordsFor(mark), time: when(mark.at) };
    const head = x > X(scene.now) + 6 && headsOf(row).find((one) => one.task && Math.abs(one.depth - far) <= 14);
    if (head) return { row: row.key, x, y, task: head.task, text: [head.task.title, head.wait === 'issue' && troublesOf(head.task.works || [head.task])].filter(Boolean).join('\n'), time: T.since(when(head.task.start)) };
    const near = row.tasks.filter((task) => Math.abs(depthOf(task) - far) <= 12 && x >= X(task.start) - 4 && x <= Math.max(X(task.end), X(task.start) + SHORTEST) + 6);
    const task = near.find((one) => one.parts.some(([from, to]) => x >= X(from) - 3 && x <= X(to) + 3)) || near[0];
    if (task) {
      const found = task.parts.findIndex(([, to]) => x <= X(to) + 3), i = found < 0 && task.end === task.last ? task.parts.length - 1 : found, part = task.parts[i];
      if (part && x >= X(part[0]) - 4) return { row: row.key, x, y, task, year: row.year, text: row.year ? labelText(row) : task.title, time: row.year ? '' : part[1] === scene.now ? T.since(when(part[0])) : range(...part) };
      const from = (part ? task.parts[i - 1] : task.parts.at(-1))[1], to = part ? part[0] : task.end;
      return { row: row.key, x, y, task, year: row.year, text: row.year ? restFor(to - from) : `${task.title}\n${restFor(to - from)}`, time: row.year ? `${monthDay(from)}–${monthDay(to)}` : part ? range(from, to) : T.since(when(from)) };
    }
    const gap = Math.abs(far) <= 12 && row.line.find((one) => one.rest && x >= X(one.from) && x <= X(one.to));
    if (gap) return { row: row.key, x, y, task: gap.of, text: restFor(gap.to - gap.from), time: range(gap.from, gap.to) };
  }
  return null;
}
const labelText = (row) => (row.since ? T.since(monthDay(row.since)) : `${monthDay(row.start)}–${monthDay(row.last)}`);
const MANY = 6;
function wordsFor(mark) {
  const say = ({ kind, text, why }) => (kind === 'ship' ? T.release(text) : kind === 'fail' ? T.checks(text) : [text, kind === 'done' ? T.work.merged : T.work.dropped].join(' ') + (why ? `\n${why}` : ''));
  const more = mark.with.length + 1 - MANY;
  return [mark, ...mark.with].slice(0, MANY).map(say).join('\n') + (more > 0 ? `\n${T.more(more)}` : '');
}
function hover(found) {
  const same = found?.row === state.hover?.row;
  state.hover = found;
  $('tip').hidden = !found?.text;
  if (found?.text) {
    const { task } = found, isByTask = isTogether() && state.by === 'project' && !found.year, name = isByTask ? namesOf(task.people) : state.by === 'agent' || found.year ? task.project?.name || nameOf(task.agent) : nameOf(task.agent, task.model);
    $('tip').replaceChildren(h('span', { class: 'who' }, isByTask ? faces(task.people) : logo(task.agent), name || ''), h('span', { class: 'text' }, found.text), ...(found.time ? [h('small', {}, found.time)] : []));
    const left = $('lines').offsetLeft, wide = $('area').clientWidth - seen.covered;
    $('tip').style.left = `${clamp(left + found.x + 12, 0, wide - $('tip').offsetWidth - 8)}px`;
    $('tip').style.top = `${found.y + 18}px`;
  }
  if (!same) draw();
}

let settling = 0;
function hold(span, end) {
  if (state.hover) hover(null);
  seen.span = span;
  seen.end = end ?? scene.now;
  state.end = end;
  course.span = [seen.span, seen.span];
  course.end = [seen.end, seen.end];
  draw();
  clearTimeout(settling);
}
const drag = (px) => hold(seen.span, endFor(seen.end, nowX() + px));
const settle = (change = {}) => { settling = setTimeout(() => choose(change, 320), STILL); };

function point(t) {
  state.head = t && X(scene.now) - X(t) > 6 ? Math.max(t, farFrom(scene.now)) : null;
  draw();
}
function endWith(head, span, end) {
  if (!head) return end;
  const x = nowX() + reach() * (scaled(head, span) - scaled(end ?? scene.now, span));
  return isSeen(x) ? end : endFor(head, nowX() / 2, span);
}
function lastDay() {
  const span = state.span === YEAR ? state.near : state.span;
  return dayOf(state.end ? timeOf(scaled(state.end, span) + (widthOf() - nowX()) / reach(), span) - MINUTE : scene.now);
}
const endOn = (day, span) => (day >= dayOf(scene.now) ? null : endFor(dayOf(day, 1), widthOf(), span));

function look(span) {
  if (span === YEAR) return choose({ span, all: false, row: null }, 800);
  const { head } = state, held = head && state.span !== YEAR && isSeen(X(head));
  const end = !state.end ? endWith(head, span, null) : held ? endFor(head, X(head), span) : endOn(lastDay(), span);
  choose({ span, near: span, end, all: false }, 560 + 80 * Math.abs(span - state.span));
}
const page = (way) => choose({ end: endOn(dayOf(lastDay(), way * SPANS[state.span]), state.span) });

function zoom(by, x) {
  if (state.span === YEAR) {
    if (by < 0) choose({ span: MONTH, near: MONTH });
    return;
  }
  const t = timeAt(x), span = clamp(seen.span + by, TODAY, YEAR - 0.6), next = span > YEAR - 0.8 ? YEAR : Math.min(Math.round(span), MONTH);
  hold(span, endFor(t, x, span));
  const near = Math.min(next, MONTH);
  settle({ span: next, near, end: endFor(t, x, near) });
}

function choose(change, ms = 560) {
  clearTimeout(settling);
  Object.assign(state, change, { hover: null });
  $('tip').hidden = true;
  render(ms);
}
/** Opening is a step in the browser's history, so its own Back button closes it. */
function visit(place) {
  history.pushState({ ...HOME, ...place }, '');
  arrive(history.state);
}
function arrive(place) {
  scrollTo(0, 0);
  before = null;
  choose({ ...HOME, ...place, all: false });
}

$('gear').append(icon('gear'));
$('gear').setAttribute('aria-label', T.settings);
$('gear').onclick = () => visit({ settings: true });
$('back').append(icon('back'));
$('back').setAttribute('aria-label', T.back);
$('back').onclick = () => history.back();
$('together').onclick = () => choose({ together: !state.together, who: null, ...(state.by === 'agent' && { open: null, row: null }) }, 240);
$('mates').onclick = ({ target }) => { const key = target.closest('button')?.dataset.key; if (key) choose({ who: key === state.who ? null : key }, 0); };
$('bys').onclick = ({ target }) => target.dataset.key && choose({ by: target.dataset.key, all: false });
$('span').append(...T.spans.map((name, i) => h('option', { value: i }, name)));
$('span').setAttribute('aria-label', T.span);
$('span').onchange = ({ target }) => {
  target.blur();
  look(Number(target.value));
};
for (const [id, way] of [['before', -1], ['after', 1]]) {
  $(id).append(icon(id));
  $(id).setAttribute('aria-label', T[id]);
  $(id).onclick = () => page(way);
}
$('today').textContent = T.today;
$('today').onclick = () => choose({ end: null, head: null });
$('boxes').onclick = ({ target }) => { const box = target.closest('.box'); if (box) visit({ open: box.dataset.key }); };
/** Where the timeline was before the panel, to go back to. */
let before = null;
function press(row, task) {
  if (state.row === row && (state.task ?? row) === task) return shut();
  if (!state.row) {
    before = state.end;
    if (isWhole()) history.pushState({ ...history.state, row, task, isWhole: true }, '');
  }
  choose({ row, task }, 320);
}
function shut() {
  if (history.state?.isWhole) return history.back();
  history.replaceState({ ...history.state, row: null, task: null }, '');
  choose({ row: null, task: null, end: before }, 320);
}
$('shut').onclick = shut;
$('shut').setAttribute('aria-label', T.shut);
$('names').onclick = ({ target }) => {
  const label = scene.labels.find(({ key }) => key === target.closest('.row')?.dataset.key);
  if (!label) return;
  if (label.isRest) unfold(label.row.key);
  else if (!scene.opened) visit({ open: label.group.key });
  else if (state.span !== YEAR) press(label.row.key, label.key);
};
const unfold = (key) => { if (!state.unfolded.delete(key)) state.unfolded.add(key); render(320); };
$('more').onclick = () => choose({ all: !state.all });
$('page').addEventListener('click', ({ target }) => {
  const more = target.closest('.more')?.dataset.key, entry = target.closest('button.entry');
  if (more) unfold(more);
  if (!entry || String(getSelection())) return;
  const key = entry.dataset.key;
  if (!unfolded.delete(key)) unfolded.add(key);
  entry.querySelector('.text').classList.toggle('whole');
  render();
});
const placeOf = (event) => event.clientX - $('axis').getBoundingClientRect().left;
let held = null;
function carry() {
  if (!held?.pointing) return;
  const over = held.x < EDGE ? EDGE - held.x : Math.min(widthOf() - EDGE - held.x, 0);
  if (over && canMove()) {
    drag(clamp(over / 4, -24, 24));
    point(timeAt(clamp(held.x, 0, widthOf())));
  }
  requestAnimationFrame(carry);
}
$('time').addEventListener('pointerdown', (event) => {
  held = null;
  if (!event.isPrimary || event.button !== 0 || state.span === YEAR) return;
  const x = placeOf(event), ruler = event.target.closest('#axis'), onNow = event.target.closest('.now, #now');
  if (!ruler && !event.target.closest('#lines, .row, .box')) return;
  held = { x, y: event.clientY, points: Boolean(ruler || onNow || event.target.closest('#head')), moved: false };
  if (ruler && !onNow && x >= 0) { point(timeAt(x)); held.moved = true; follow(event); }
});
function follow(event) {
  $('time').setPointerCapture(event.pointerId);
  $('time').classList.add(held.points ? 'pointing' : 'moving');
  if (state.hover) hover(null);
  held.pointing = held.points;
  if (held.pointing) requestAnimationFrame(carry);
}
$('time').addEventListener('pointermove', (event) => {
  if (!held) return;
  const x = placeOf(event), by = x - held.x;
  if (!held.moved) {
    if (Math.abs(by) < 4 || Math.abs(by) < Math.abs(event.clientY - held.y) || !(held.points || canMove())) return;
    held.moved = true;
    follow(event);
  }
  held.x = x;
  if (held.points) point(timeAt(clamp(x, 0, widthOf()))); else drag(by);
});
for (const end of ['pointerup', 'pointercancel']) {
  $('time').addEventListener(end, () => {
    if (held?.moved) settle();
    if (held) held.pointing = false;
    $('time').classList.remove('moving', 'pointing');
  });
}
$('time').addEventListener('click', (event) => {
  const dragged = held?.moved;
  held = null;
  if (dragged) return event.stopPropagation();
  const row = event.target.closest('#heads button')?.dataset.row ?? hoverAt(event)?.row, label = scene.labels.find(({ key }) => key === row);
  if (event.target.closest('.now')) choose({ end: null, head: null });
  else if (event.target.closest('#heads button')) {
    const { task, label: key } = event.target.closest('#heads button').dataset;
    if (scene.opened) press(row, key);
    else visit({ open: label.group.key, ...(label.group.rows.some((one) => one.key === row) ? { row, task: key } : { row: label.group.rows.find((one) => one.tasks.some(({ id }) => id === task))?.key ?? null }) });
  }
  else if (event.target.closest('#lines') && state.span !== YEAR) point(timeAt(clamp(placeOf(event), 0, widthOf())));
}, true);
$('time').addEventListener('wheel', (event) => {
  if (event.ctrlKey) {
    event.preventDefault();
    zoom(clamp(event.deltaY, -40, 40) * 0.01, clamp(event.clientX - $('axis').getBoundingClientRect().left, 0, widthOf()));
  } else if (canMove() && Math.abs(event.deltaX) > Math.abs(event.deltaY)) {
    event.preventDefault();
    drag(-event.deltaX);
    settle();
  }
}, { passive: false });
$('area').onpointermove = (event) => { if (scene && !held?.moved && event.pointerType === 'mouse') hover(hoverAt(event)); };
$('area').onpointerleave = () => { if (scene && state.hover) hover(null); };
addEventListener('popstate', ({ state: place }) => {
  if (place && place.open === state.open && !place.settings && !state.settings) choose({ row: place.row, task: place.task }); else arrive(place);
});
addEventListener('keydown', ({ key, altKey, ctrlKey, metaKey, target }) => {
  if (!scene || target === $('span') || altKey || ctrlKey || metaKey) return;
  if (key === 'Escape') { if (state.head) choose({ head: null }, 0); else if (!$('side').hidden) shut(); else if (state.open || state.settings) history.back(); }
  const way = { ArrowLeft: -1, ArrowRight: 1 }[key];
  if (!way || state.settings || state.span === YEAR) return;
  const t = Math.max((state.head ?? scene.now) + way * SPANS[state.span] * HOUR, farFrom(scene.now));
  const head = t < scene.now ? t : null;
  choose({ head, end: endWith(head ?? scene.now, state.span, state.end) }, 240);
});
addEventListener('resize', () => render());

document.documentElement.lang = locale;
Object.assign(state, history.state);
addEventListener('hashchange', () => location.reload());
listen();
setInterval(() => { if (!course || performance.now() > course.start + course.ms) render(); }, 15000);
